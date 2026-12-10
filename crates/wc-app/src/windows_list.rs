//! As janelas abertas: quais são, uma miniatura de cada e trazê-las à frente.

#![allow(unsafe_code)] // Só há APIs do Win32 para isso.

use std::{
    ffi::c_void,
    path::Path,
    sync::{Mutex, PoisonError},
};

use wc_core::windows::{OpenWindow, Thumbnail, Windows};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
                CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HALFTONE,
                ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode, StretchBlt,
            },
        },
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
            QueryFullProcessImageNameW, TerminateProcess,
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook},
            Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
                SendInput, VIRTUAL_KEY,
            },
            WindowsAndMessaging::{
                EVENT_SYSTEM_FOREGROUND, EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE,
                GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
                GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW,
                SW_RESTORE, SetForegroundWindow, ShowWindowAsync, WINEVENT_OUTOFCONTEXT, WM_CLOSE,
                WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
            },
        },
    },
    core::{BOOL, PWSTR},
};

/// Desenha também o conteúdo feito pela placa de vídeo.
const PW_RENDERFULLCONTENT: u32 = 2;
/// Uma tecla sem função, só para o Windows aceitar a troca de janela.
const UNASSIGNED_KEY: u16 = 0xe8;

pub struct WindowsList;

/// As janelas de programa que já estiveram em foco, a mais recente primeiro.
static FOCUSED: Mutex<Vec<isize>> = Mutex::new(Vec::new());
const HISTORY: usize = 8;

/// O foco emprestado ao HUB: a janela dele e a que estava em foco antes.
static LOAN: Mutex<Option<(isize, isize)>> = Mutex::new(None);

fn current_window() -> isize {
    // SAFETY: sem argumentos.
    unsafe { GetForegroundWindow() }.0 as isize
}

/// A janela que o usuário vê como a em foco: com o HUB nele, a de antes.
fn lender(loan: Option<(isize, isize)>, current: isize) -> isize {
    match loan {
        Some((holder, from)) if holder == current => from,
        _ => current,
    }
}

/// Traz a janela do HUB para a frente, lembrando de quem era o foco.
pub fn borrow_focus(holder: isize) {
    {
        let mut loan = LOAN.lock().unwrap_or_else(PoisonError::into_inner);
        let from = lender(*loan, current_window());
        *loan = Some((holder, from));
    }
    WindowsList.activate(holder);
}

/// Devolve o foco, a não ser que outra janela já o tenha. Retorna a do HUB.
pub fn return_focus() -> Option<isize> {
    let (holder, from) = LOAN.lock().unwrap_or_else(PoisonError::into_inner).take()?;
    if current_window() == holder && from != holder && WindowsList.exists(from) {
        WindowsList.activate(from);
    }
    Some(holder)
}

/// Põe `id` na frente do histórico.
fn remember(history: &mut Vec<isize>, id: isize) {
    history.retain(|&other| other != id);
    history.insert(0, id);
    history.truncate(HISTORY);
}

/// A primeira do histórico que não é a atual e ainda serve.
fn before(
    history: &[isize],
    current: Option<isize>,
    usable: impl Fn(isize) -> bool,
) -> Option<isize> {
    history
        .iter()
        .copied()
        .find(|&id| Some(id) != current && usable(id))
}

unsafe extern "system" fn focus_changed(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let id = window.0 as isize;
    if describe(id).is_some() {
        remember(
            &mut FOCUSED.lock().unwrap_or_else(PoisonError::into_inner),
            id,
        );
    }
}

/// Passa a acompanhar o foco. Precisa de uma thread que atenda mensagens; o
/// Windows só avisa nas trocas, então não custa nada parado.
pub fn follow_focus() {
    // SAFETY: a função vale enquanto o processo existir.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(focus_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    if hook.is_invalid() {
        wc_core::log!("sem histórico de janelas em foco");
    }
    // A que já está em foco entra de saída.
    if let Some(current) = WindowsList.foreground() {
        remember(
            &mut FOCUSED.lock().unwrap_or_else(PoisonError::into_inner),
            current.id,
        );
    }
}

fn handle(id: isize) -> HWND {
    HWND(id as *mut c_void)
}

unsafe extern "system" fn collect(window: HWND, found: LPARAM) -> BOOL {
    // SAFETY: `found` é o vetor passado a `EnumWindows`, vivo durante a chamada.
    let found = unsafe { &mut *(found.0 as *mut Vec<isize>) };
    found.push(window.0 as isize);
    true.into()
}

/// A janela como o Alt+Tab a mostraria, ou `None`.
fn describe(id: isize) -> Option<OpenWindow> {
    let window = handle(id);
    // SAFETY: consultas sobre uma janela; uma que já fechou só devolve falha.
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            return None;
        }
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        let listed = style & WS_EX_APPWINDOW.0 != 0;
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        if !listed && (style & WS_EX_TOOLWINDOW.0 != 0 || owned) {
            return None;
        }
        // Escondidas pelo Windows: outra área de trabalho ou app suspenso.
        let mut cloaked = 0u32;
        let asked = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        if asked.is_ok() && cloaked != 0 {
            return None;
        }
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        if process == std::process::id() {
            return None;
        }
        let mut title = [0; 256];
        let length = GetWindowTextW(window, &mut title).max(0) as usize;
        if length == 0 {
            return None;
        }
        Some(OpenWindow {
            id,
            title: String::from_utf16_lossy(&title[..length]),
            app: program(process).unwrap_or_default(),
            minimized: IsIconic(window).as_bool(),
        })
    }
}

fn program(process: u32) -> Option<String> {
    // SAFETY: o identificador é fechado logo depois; o tamanho é o do buffer.
    let path = unsafe {
        let opened = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut path = [0; 520];
        let mut length = path.len() as u32;
        let asked = QueryFullProcessImageNameW(
            opened,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        // Uma falha ao fechar não tem o que ser feito.
        let _ = CloseHandle(opened);
        asked.ok()?;
        String::from_utf16_lossy(&path[..length as usize])
    };
    Path::new(&path)
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
}

/// A moldura que o Windows põe em volta dos apps da Loja.
const FRAME_HOST: &str = "ApplicationFrameHost";

/// O processo a encerrar para a janela `window`. Nos apps da Loja a janela é de
/// um processo do Windows, comum a todos eles; o do app é o de uma janela filha.
/// `None` quando não dá para saber, para não encerrar o processo errado.
fn owner_process(window: HWND) -> Option<u32> {
    let mut process = 0;
    // SAFETY: o ponteiro vale durante a chamada.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    if process == 0 || process == std::process::id() {
        return None;
    }
    if program(process).as_deref() != Some(FRAME_HOST) {
        return Some(process);
    }
    let mut children: Vec<isize> = Vec::new();
    // SAFETY: o vetor vive durante a enumeração, que é síncrona. O retorno não
    // indica falha.
    let _ = unsafe {
        EnumChildWindows(
            Some(window),
            Some(collect),
            LPARAM((&raw mut children) as isize),
        )
    };
    children.into_iter().find_map(|child| {
        let mut other = 0;
        // SAFETY: como acima.
        unsafe { GetWindowThreadProcessId(handle(child), Some(&mut other)) };
        (other != 0 && other != process).then_some(other)
    })
}

/// O maior tamanho com a proporção de `width` x `height` que cabe no limite.
fn fit(width: i32, height: i32, max_width: u32, max_height: u32) -> (i32, i32) {
    let scale = (max_width as f32 / width as f32)
        .min(max_height as f32 / height as f32)
        .min(1.);
    (
        ((width as f32 * scale) as i32).max(1),
        ((height as f32 * scale) as i32).max(1),
    )
}

impl Windows for WindowsList {
    fn list(&self) -> Vec<OpenWindow> {
        let mut found: Vec<isize> = Vec::new();
        // SAFETY: o vetor vive durante a enumeração, que é síncrona.
        let listed = unsafe { EnumWindows(Some(collect), LPARAM((&raw mut found) as isize)) };
        if let Err(error) = listed {
            wc_core::log!("não foi possível listar as janelas: {error}");
        }
        found.into_iter().filter_map(describe).collect()
    }

    fn thumbnail(&self, id: isize, width: u32, height: u32) -> Option<Thumbnail> {
        let window = handle(id);
        // SAFETY: os objetos de desenho criados aqui são todos apagados antes de
        // sair, e o buffer lido tem o tamanho da imagem criada.
        unsafe {
            if !IsWindow(Some(window)).as_bool() || IsIconic(window).as_bool() {
                return None;
            }
            let mut outer = RECT::default();
            GetWindowRect(window, &mut outer).ok()?;
            // Sem a margem invisível que o Windows deixa em volta.
            let mut frame = outer;
            if DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut frame).cast(),
                size_of::<RECT>() as u32,
            )
            .is_err()
            {
                frame = outer;
            }
            let (full_width, full_height) = (outer.right - outer.left, outer.bottom - outer.top);
            let (shown_width, shown_height) = (frame.right - frame.left, frame.bottom - frame.top);
            if full_width <= 0 || full_height <= 0 || shown_width <= 0 || shown_height <= 0 {
                return None;
            }
            let (small_width, small_height) = fit(shown_width, shown_height, width, height);

            let screen = GetDC(None);
            let full = CreateCompatibleDC(Some(screen));
            let full_bitmap = CreateCompatibleBitmap(screen, full_width, full_height);
            let previous_full = SelectObject(full, full_bitmap.into());
            let drawn = PrintWindow(window, full, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT));

            let header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: small_width,
                    // Negativa: as linhas vêm de cima para baixo.
                    biHeight: -small_height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let small = CreateCompatibleDC(Some(screen));
            let section = CreateDIBSection(None, &header, DIB_RGB_COLORS, &mut bits, None, 0).ok();
            let pixels = section.and_then(|section| {
                let previous = SelectObject(small, section.into());
                SetStretchBltMode(small, HALFTONE);
                let copied = drawn.as_bool()
                    && StretchBlt(
                        small,
                        0,
                        0,
                        small_width,
                        small_height,
                        Some(full),
                        frame.left - outer.left,
                        frame.top - outer.top,
                        shown_width,
                        shown_height,
                        SRCCOPY,
                    )
                    .as_bool();
                let pixels = copied.then(|| {
                    let length = (small_width * small_height * 4) as usize;
                    let mut pixels = std::slice::from_raw_parts(bits.cast::<u8>(), length).to_vec();
                    // A cópia não preenche a transparência.
                    pixels.chunks_mut(4).for_each(|pixel| pixel[3] = 255);
                    pixels
                });
                SelectObject(small, previous);
                let _ = DeleteObject(section.into());
                pixels
            });
            SelectObject(full, previous_full);
            let _ = DeleteObject(full_bitmap.into());
            let _ = DeleteDC(full);
            let _ = DeleteDC(small);
            ReleaseDC(None, screen);

            pixels.map(|pixels| Thumbnail {
                width: small_width as u32,
                height: small_height as u32,
                pixels,
            })
        }
    }

    fn foreground(&self) -> Option<OpenWindow> {
        let loan = *LOAN.lock().unwrap_or_else(PoisonError::into_inner);
        describe(lender(loan, current_window()))
    }

    fn previous(&self) -> Option<isize> {
        let current = self.foreground().map(|window| window.id);
        let history = FOCUSED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        before(&history, current, |id| describe(id).is_some())
    }

    fn exists(&self, id: isize) -> bool {
        // SAFETY: um identificador qualquer só devolve falso.
        unsafe { IsWindow(Some(handle(id))) }.as_bool()
    }

    fn program(&self, id: isize) -> Option<String> {
        program(owner_process(handle(id))?)
    }

    fn close(&self, id: isize) {
        // SAFETY: só envia o pedido; uma janela que já fechou devolve falha.
        let sent = unsafe { PostMessageW(Some(handle(id)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if let Err(error) = sent {
            wc_core::log!("não foi possível fechar a janela: {error}");
        }
    }

    fn kill(&self, id: isize) {
        let Some(process) = owner_process(handle(id)) else {
            wc_core::log!("o programa desta janela não pôde ser identificado");
            return;
        };
        // SAFETY: o identificador é fechado logo depois.
        let ended = unsafe {
            OpenProcess(PROCESS_TERMINATE, false, process).and_then(|opened| {
                let ended = TerminateProcess(opened, 1);
                let _ = CloseHandle(opened);
                ended
            })
        };
        if let Err(error) = ended {
            // Um programa de administrador não pode ser encerrado daqui.
            wc_core::log!("não foi possível finalizar o programa: {error}");
        }
    }

    fn activate(&self, id: isize) {
        let window = handle(id);
        let key = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(UNASSIGNED_KEY),
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        // SAFETY: o tamanho informado é o da estrutura.
        unsafe {
            if IsIconic(window).as_bool() {
                let _ = ShowWindowAsync(window, SW_RESTORE);
            }
            // O Windows só deixa trocar de janela quem acabou de gerar entrada.
            SendInput(
                &[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)],
                size_of::<INPUT>() as i32,
            );
            if !SetForegroundWindow(window).as_bool() {
                wc_core::log!("o Windows não trouxe a janela para a frente");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_previous_window_is_the_last_one_focused_before() {
        let mut history = Vec::new();
        for id in [1, 2, 3, 2] {
            remember(&mut history, id);
        }
        assert_eq!(history, [2, 3, 1]);
        assert_eq!(before(&history, Some(2), |_| true), Some(3));
        // A 3 fechou.
        assert_eq!(before(&history, Some(2), |id| id != 3), Some(1));
        assert_eq!(before(&[2], Some(2), |_| true), None);
    }

    #[test]
    fn the_hub_does_not_count_as_the_focused_window() {
        assert_eq!(lender(Some((9, 4)), 9), 4);
        // Outra janela tomou o foco do HUB.
        assert_eq!(lender(Some((9, 4)), 7), 7);
        assert_eq!(lender(None, 7), 7);
    }

    #[test]
    fn a_thumbnail_keeps_the_proportion_and_never_grows() {
        assert_eq!(fit(1920, 1080, 320, 180), (320, 180));
        assert_eq!(fit(500, 1000, 320, 180), (90, 180));
        assert_eq!(fit(100, 50, 320, 180), (100, 50));
    }

    #[test]
    fn windows_lists_the_open_windows_and_draws_them() {
        let all = WindowsList.list();
        // Visível com `-- --nocapture`: só o programa e se houve miniatura.
        for window in &all {
            let drawn = WindowsList.thumbnail(window.id, 320, 180);
            if let Some(image) = &drawn {
                assert_eq!(
                    image.pixels.len(),
                    (image.width * image.height * 4) as usize
                );
            }
            println!(
                "{}: miniatura {}, minimizada {}",
                window.app,
                drawn.is_some(),
                window.minimized
            );
        }
    }
}
