//! Ícone do app na bandeja do sistema e o controle da janela que ele recolhe.
//!
//! O ícone pertence a uma thread própria, com uma janela invisível que recebe os
//! cliques. Assim o menu, que o Windows executa em um laço próprio, não trava a
//! interface.

// Chamadas Win32 para a janela invisível, o ícone e o menu. As estruturas e os
// textos apontados vivem durante cada chamada.
#![allow(unsafe_code)]

use std::{
    cell::RefCell,
    io,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
};

use async_channel::Sender;
use wc_core::{AppRequest, Tray, TrayLabels, WindowId};
use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem,
                GetSystemMetricsForDpi, SetThreadDpiAwarenessContext,
            },
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION,
                NIN_SELECT, NINF_KEY, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
                DestroyMenu, DispatchMessageW, GetMessageW, HICON, IMAGE_ICON, IsIconic,
                LR_DEFAULTCOLOR, LoadImageW, MF_SEPARATOR, MF_STRING, MSG, PostMessageW,
                PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
                SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, SetMenuDefaultItem,
                ShowWindowAsync, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
                TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU,
                WM_DESTROY, WM_NULL, WNDCLASSW, WS_OVERLAPPED,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

/// Recurso do ícone no executável (ver `resources/app.rc`).
const APP_ICON: usize = 1;
/// Identificador do ícone entre os desta janela.
const ICON_ID: u32 = 1;
/// Mensagem com que o Windows avisa dos cliques no ícone.
const CALLBACK: u32 = WM_APP + 1;
const TOOLTIP: &str = "Win-Controlled";

const OPEN_ITEM: usize = 1;
const QUIT_ITEM: usize = 2;

/// O que a thread do ícone e a interface compartilham.
struct Shared {
    labels: Mutex<TrayLabels>,
    /// O ícone está na bandeja.
    shown: AtomicBool,
    /// A janela invisível, para a interface lhe enviar pedidos.
    window: AtomicIsize,
}

/// Dados da thread do ícone, usados pela função da janela.
struct State {
    requests: Sender<AppRequest>,
    shared: Arc<Shared>,
    icon: HICON,
    /// Aviso de que a barra de tarefas foi recriada e perdeu os ícones.
    taskbar_created: u32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Mantém o ícone na bandeja. Remove-o ao ser descartado.
pub struct SystemTray {
    /// A janela invisível.
    window: isize,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl SystemTray {
    /// `requests` recebe o que o usuário pedir pelo ícone.
    pub fn spawn(requests: Sender<AppRequest>) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            // Substituídos pela interface assim que ela abre.
            labels: Mutex::new(TrayLabels {
                open: "Open Win-Controlled",
                quit: "Quit",
            }),
            shown: AtomicBool::new(false),
            window: AtomicIsize::new(0),
        });
        let (started, start) = mpsc::channel();
        let thread = thread::Builder::new().name("tray".into()).spawn({
            let shared = Arc::clone(&shared);
            move || run(requests, shared, &started)
        })?;
        let window = start
            .recv()
            .map_err(|_| io::Error::other("a thread da bandeja terminou ao começar"))?
            .map_err(io::Error::other)?;
        shared.window.store(window, Ordering::Release);
        Ok(Self {
            window,
            shared,
            thread: Some(thread),
        })
    }

    /// Acesso ao ícone para a interface.
    pub fn handle(&self) -> TrayHandle {
        TrayHandle(Arc::clone(&self.shared))
    }
}

impl Drop for SystemTray {
    fn drop(&mut self) {
        // O fechamento padrão destrói a janela, que remove o ícone.
        // SAFETY: ver o topo do módulo.
        let closing = unsafe {
            PostMessageW(
                Some(window(self.window)),
                windows::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if let Err(error) = closing {
            // Sem a mensagem a thread não termina; esperar por ela travaria.
            wc_core::log!("não foi possível remover o ícone da bandeja: {error}");
            return;
        }
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            wc_core::log!("a thread da bandeja terminou com erro");
        }
    }
}

pub struct TrayHandle(Arc<Shared>);

impl Tray for TrayHandle {
    fn is_available(&self) -> bool {
        self.0.shown.load(Ordering::Relaxed)
    }

    fn set_labels(&self, labels: TrayLabels) {
        *self.0.labels.lock().unwrap_or_else(PoisonError::into_inner) = labels;
    }

    fn is_minimized(&self, id: WindowId) -> bool {
        // SAFETY: ver o topo do módulo.
        unsafe { IsIconic(window(id.0)) }.as_bool()
    }

    // A versão assíncrona não reentra na janela enquanto a interface trabalha.
    fn hide_window(&self, id: WindowId) {
        // O retorno informa a situação anterior, e não uma falha.
        // SAFETY: ver o topo do módulo.
        let _ = unsafe { ShowWindowAsync(window(id.0), SW_HIDE) };
    }

    fn show_window(&self, id: WindowId) {
        // `SW_RESTORE` também devolve uma janela minimizada ao tamanho anterior.
        let command = if self.is_minimized(id) {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        // SAFETY: ver o topo do módulo.
        let _ = unsafe { ShowWindowAsync(window(id.0), command) };
    }
}

fn window(id: isize) -> HWND {
    HWND(id as *mut _)
}

/// Cria a janela invisível e o ícone e atende às mensagens até a janela ser
/// destruída.
fn run(
    requests: Sender<AppRequest>,
    shared: Arc<Shared>,
    started: &mpsc::Sender<windows::core::Result<isize>>,
) {
    let window = match create(requests, shared) {
        Ok(window) => window,
        Err(error) => {
            // Falha apenas se quem criou já desistiu.
            let _ = started.send(Err(error));
            return;
        }
    };
    if !add_icon(window) {
        // A barra de tarefas pode ainda não existir; o aviso dela tenta de novo.
        wc_core::log!("o ícone ainda não pôde ser mostrado na bandeja");
    }
    let _ = started.send(Ok(window.0 as isize));

    let mut message = MSG::default();
    // SAFETY: ver o topo do módulo.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        // SAFETY: idem; a mensagem foi preenchida acima.
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    if let Some(state) = STATE.take() {
        // SAFETY: o ícone foi carregado por `create` e não está mais em uso.
        if let Err(error) = unsafe { DestroyIcon(state.icon) } {
            wc_core::log!("ícone da bandeja não liberado: {error}");
        }
    }
}

fn create(requests: Sender<AppRequest>, shared: Arc<Shared>) -> windows::core::Result<HWND> {
    // SAFETY: ver o topo do módulo.
    unsafe {
        // Para o ícone e o menu saírem nítidos em telas ampliadas.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();

        let dpi = GetDpiForSystem();
        let icon = LoadImageW(
            Some(instance),
            // Um número no lugar do nome identifica o recurso.
            PCWSTR(APP_ICON as *const u16),
            IMAGE_ICON,
            GetSystemMetricsForDpi(SM_CXSMICON, dpi),
            GetSystemMetricsForDpi(SM_CYSMICON, dpi),
            LR_DEFAULTCOLOR,
        )?;
        let icon = HICON(icon.0);
        STATE.set(Some(State {
            requests,
            shared,
            icon,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
        }));

        let class = w!("Win-Controlled.Tray");
        let definition = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassW(&definition) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        // Uma janela comum, nunca mostrada: as exclusivas de mensagens não
        // recebem o aviso de que a barra de tarefas foi recriada.
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            PCWSTR::null(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
}

fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ICON_ID,
        ..Default::default()
    }
}

/// Mostra o ícone, substituindo o que houver. Devolve se ele está na bandeja.
fn add_icon(window: HWND) -> bool {
    STATE.with_borrow(|state| {
        let Some(state) = state else {
            return false;
        };
        let mut data = icon_data(window);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = CALLBACK;
        data.hIcon = state.icon;
        // O restante do campo fica zerado e termina o texto.
        for (target, unit) in data.szTip.iter_mut().zip(TOOLTIP.encode_utf16()) {
            *target = unit;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: ver o topo do módulo.
        let shown = unsafe {
            // Falha quando ainda não há um ícone, o caso comum.
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            Shell_NotifyIconW(NIM_ADD, &data).as_bool()
                && Shell_NotifyIconW(NIM_SETVERSION, &data).as_bool()
        };
        state.shared.shown.store(shown, Ordering::Relaxed);
        shown
    })
}

fn remove_icon(window: HWND) {
    // SAFETY: ver o topo do módulo. A falha indica que não há ícone.
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &icon_data(window)) };
    STATE.with_borrow(|state| {
        if let Some(state) = state {
            state.shared.shown.store(false, Ordering::Relaxed);
        }
    });
}

fn send(request: AppRequest) {
    STATE.with_borrow(|state| {
        if let Some(state) = state {
            // Falha apenas quando a interface já foi encerrada.
            let _ = state.requests.try_send(request);
        }
    });
}

/// Mostra o menu do ícone e espera a escolha.
fn show_menu(window: HWND, x: i32, y: i32) {
    // Copiados antes: o menu atende mensagens enquanto está aberto.
    let Some(labels) = STATE.with_borrow(|state| {
        state.as_ref().map(|state| {
            *state
                .shared
                .labels
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        })
    }) else {
        return;
    };

    let chosen = (|| {
        // SAFETY: ver o topo do módulo; o menu é destruído antes de sair.
        unsafe {
            let menu = CreatePopupMenu()?;
            let filled = AppendMenuW(menu, MF_STRING, OPEN_ITEM, &HSTRING::from(labels.open))
                .and_then(|()| AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()))
                .and_then(|()| AppendMenuW(menu, MF_STRING, QUIT_ITEM, &HSTRING::from(labels.quit)))
                // Em negrito: o mesmo que um clique no ícone.
                .and_then(|()| SetMenuDefaultItem(menu, OPEN_ITEM as u32, 0));
            let chosen = filled.map(|()| {
                // Sem a janela em primeiro plano, o menu não fecha em um clique
                // fora dele.
                let _ = SetForegroundWindow(window);
                let chosen = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                    x,
                    y,
                    None,
                    window,
                    None,
                );
                // Recomendado pela documentação para o próximo menu abrir.
                let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
                chosen.0 as usize
            });
            DestroyMenu(menu)?;
            chosen
        }
    })();

    match chosen {
        Ok(OPEN_ITEM) => send(AppRequest::Open),
        Ok(QUIT_ITEM) => send(AppRequest::Quit),
        // O menu foi fechado sem escolha.
        Ok(_) => {}
        Err(error) => wc_core::log!("não foi possível mostrar o menu da bandeja: {error}"),
    }
}

/// As coordenadas vêm em duas metades com sinal: monitores à esquerda ou acima
/// do principal têm posições negativas.
fn coordinates(packed: usize) -> (i32, i32) {
    let half = |value: usize| i32::from(value as u16 as i16);
    (half(packed), half(packed >> 16))
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        CALLBACK => {
            // Com `NOTIFYICON_VERSION_4`, o acontecimento vem na metade baixa.
            let event = u32::from(lparam.0 as u16);
            if event == NIN_SELECT || event == NIN_SELECT | NINF_KEY {
                send(AppRequest::Open);
            } else if event == WM_CONTEXTMENU {
                let (x, y) = coordinates(wparam.0);
                show_menu(window, x, y);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            remove_icon(window);
            // SAFETY: ver o topo do módulo.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => {
            let taskbar_created = STATE.with_borrow(|state| {
                state
                    .as_ref()
                    .is_some_and(|state| state.taskbar_created == message)
            });
            if taskbar_created && !add_icon(window) {
                wc_core::log!("não foi possível recolocar o ícone na bandeja");
            }
            // SAFETY: repassa a mensagem recebida do Windows.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_positions_keep_their_sign() {
        let packed = |x: i16, y: i16| usize::from(x as u16) | usize::from(y as u16) << 16;

        assert_eq!(coordinates(packed(1900, 1060)), (1900, 1060));
        assert_eq!(coordinates(packed(-1200, -5)), (-1200, -5));
    }
}
