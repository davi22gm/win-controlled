//! O lado Windows do HUB: lê os controles em segundo plano, observa o teclado
//! físico, digita, move o ponteiro e prepara as janelas sobrepostas.

#![allow(unsafe_code)] // Só há APIs do Win32 para isso.

use std::{
    collections::HashMap,
    io,
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, Thread},
    time::{Duration, Instant},
};

use async_channel::Sender;
use wc_core::{
    Controller, Controllers, WindowId,
    hub::{HubInput, HubSystem, PadState, Screen, plain_key},
    input::LiveInput,
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow},
    System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
            KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_LEFTDOWN,
            MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT, SendInput,
            VIRTUAL_KEY,
        },
        WindowsAndMessaging::{
            CallNextHookEx, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetMessageW,
            GetWindowLongPtrW, HWND_TOPMOST, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW,
            WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_POPUP, WS_VISIBLE,
        },
    },
};

use windows::core::{PCSTR, w};

use crate::{
    controllers::{WindowsControllers, is_busy},
    cursor, gamebar, input,
};

/// Intervalo da leitura dos controles.
const POLL: Duration = Duration::from_millis(10);
/// De quanto em quanto tempo procurar controles novos.
const SCAN: Duration = Duration::from_secs(2);
const SONY: u16 = 0x054c;

static EVENTS: OnceLock<Sender<HubInput>> = OnceLock::new();
static BLOCK: AtomicBool = AtomicBool::new(false);
/// Os últimos controles que tiveram um botão apertado.
static TOUCHED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Começa a ler os controles e o teclado, mandando tudo para `events`.
pub fn start(events: Sender<HubInput>) -> io::Result<()> {
    // Só a primeira chamada vale; o app só chama uma vez.
    let _ = EVENTS.set(events.clone());
    let (found, controllers) = mpsc::channel();
    thread::Builder::new()
        .name("hub-scan".into())
        .spawn(move || scan(&found))?;
    thread::Builder::new()
        .name("hub-pads".into())
        .spawn(move || read_pads(&events, &controllers))?;
    thread::Builder::new()
        .name("hub-keyboard".into())
        .spawn(watch_keyboard)?;
    Ok(())
}

#[repr(C)]
#[derive(Default)]
struct XInputState {
    packet: u32,
    buttons: u16,
    triggers: [u8; 2],
    axes: [i16; 4],
}

type XInputGetStateEx = unsafe extern "system" fn(u32, *mut XInputState) -> u32;

/// A leitura oficial dos controles de Xbox, que o Windows entrega também em
/// segundo plano. A função é a de ordinal 100, igual à documentada mais o botão
/// Guide.
struct XInput {
    get: XInputGetStateEx,
    /// Os quatro lugares: perguntar por um vazio é caro, então espera.
    retry: [Instant; 4],
}

impl XInput {
    fn load() -> Option<Self> {
        // SAFETY: a biblioteca é do Windows, carregada pelo nome do sistema, e a
        // função de ordinal 100 tem a assinatura acima.
        let get = unsafe {
            let library = LoadLibraryExW(w!("xinput1_4.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                .inspect_err(|error| wc_core::log!("XInput indisponível: {error}"))
                .ok()?;
            let address = GetProcAddress(library, PCSTR(100 as *const u8))?;
            std::mem::transmute::<unsafe extern "system" fn() -> isize, XInputGetStateEx>(address)
        };
        Some(Self {
            get,
            retry: [Instant::now(); 4],
        })
    }

    fn add_to(&mut self, state: &mut PadState) {
        for (user, retry) in self.retry.iter_mut().enumerate() {
            let now = Instant::now();
            if now < *retry {
                continue;
            }
            let mut read = XInputState::default();
            // SAFETY: o ponteiro vale durante a chamada.
            if unsafe { (self.get)(user as u32, &mut read) } == 0 {
                let input = input::gamepad_input(read.buttons, read.triggers, read.axes);
                state.add(&input, false);
            } else {
                *retry = now + Duration::from_secs(1);
            }
        }
    }
}

/// Procura os controles de tempos em tempos, sem atrasar a leitura.
fn scan(found: &mpsc::Sender<Vec<Controller>>) {
    loop {
        match WindowsControllers.list() {
            Ok(list) => {
                if found.send(list).is_err() {
                    break;
                }
            }
            Err(error) => wc_core::log!("HUB sem a lista de controles: {error}"),
        }
        thread::sleep(SCAN);
    }
}

fn read_pads(events: &Sender<HubInput>, found: &mpsc::Receiver<Vec<Controller>>) {
    // Pelo identificador: o leitor e se é da Sony.
    let mut open: HashMap<String, (Box<dyn LiveInput>, bool)> = HashMap::new();
    let mut last = PadState::default();
    let mut xinput = XInput::load();
    while !events.is_closed() {
        // Um controle sendo silenciado precisa estar fechado.
        open.retain(|id, _| !is_busy(id));
        if let Some(list) = found.try_iter().last() {
            open.retain(|id, _| list.iter().any(|known| known.id == *id));
            for controller in list {
                if !open.contains_key(&controller.id)
                    && !is_busy(&controller.id)
                    && let Ok(reader) = WindowsControllers.open(&controller.id)
                {
                    open.insert(controller.id, (reader, controller.vendor == SONY));
                }
            }
        }
        let mut state = PadState::default();
        // Quem falha sai e volta na próxima procura.
        let mut touched = Vec::new();
        open.retain(|id, (reader, sony)| match reader.read() {
            Ok(input) => {
                let mut own = PadState::default();
                own.add(&input, *sony);
                if !own.held.is_empty() {
                    touched.push(id.clone());
                }
                state.add(&input, *sony);
                true
            }
            Err(_) => false,
        });
        // Mantém os de antes quando tudo é solto: um toque rápido ainda vibra.
        if !touched.is_empty() {
            *TOUCHED.lock().unwrap_or_else(PoisonError::into_inner) = touched;
        }
        // Soma-se à leitura por aparelho, que algum programa pode atrapalhar.
        if let Some(xinput) = &mut xinput {
            xinput.add_to(&mut state);
        }
        cursor::set_stick(state.right.x, state.right.y);
        if state != last {
            last = state.clone();
            if events.send_blocking(HubInput::Pad(state)).is_err() {
                break;
            }
        }
        thread::sleep(POLL);
    }
}

/// O gancho de teclado só funciona numa thread que atende mensagens.
fn watch_keyboard() {
    // SAFETY: a função do gancho vale enquanto o processo existir.
    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_event), None, 0) };
    if let Err(error) = hook {
        wc_core::log!("sem atalhos de teclado: {error}");
        return;
    }
    let mut message = MSG::default();
    // SAFETY: o ponteiro vale durante a chamada.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {}
}

unsafe extern "system" fn key_event(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: com `code` não negativo, `lparam` aponta para esta estrutura.
        let event = unsafe { *(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // As teclas que o próprio teclado virtual digita são injetadas.
        if event.flags.0 & LLKHF_INJECTED.0 == 0 {
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if let Some(events) = EVENTS.get() {
                // Sem esperar: o Windows desliga um gancho lento.
                let _ = events.try_send(HubInput::Key {
                    key: plain_key(event.vkCode as u16),
                    down,
                });
            }
            // Só o apertar é retido: soltar passa, para nada ficar preso.
            if down && BLOCK.load(Ordering::Relaxed) {
                return LRESULT(1);
            }
        }
    }
    // SAFETY: repassa o evento como veio.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn keyboard_input(key: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(key),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    // SAFETY: o tamanho informado é o da estrutura.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        // Um programa de administrador não aceita teclas de um comum.
        wc_core::log!("o Windows recusou a entrada simulada");
    }
}

/// Setas e teclas de navegação são "estendidas".
fn flags_of(key: u16) -> KEYBD_EVENT_FLAGS {
    if matches!(key, 0x21..=0x28 | 0x2d | 0x2e | 0x5b) {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    }
}

pub struct WindowsHub {
    /// A thread do cursor; `None` se não pôde ser criada.
    mover: Option<Thread>,
    /// Pedidos de vibração, atendidos fora da thread da interface.
    motors: Option<mpsc::SyncSender<Vec<String>>>,
}

impl WindowsHub {
    pub fn new() -> Self {
        Self {
            mover: cursor::start()
                .inspect_err(|error| wc_core::log!("sem cursor do controle: {error}"))
                .ok(),
            motors: start_motors(),
        }
    }
}

fn start_motors() -> Option<mpsc::SyncSender<Vec<String>>> {
    // Um só pedido na fila: teclas rápidas não acumulam vibrações.
    let (requests, queue) = mpsc::sync_channel::<Vec<String>>(1);
    thread::Builder::new()
        .name("hub-motors".into())
        .spawn(move || {
            for ids in queue {
                for id in ids.iter().filter(|id| !is_busy(id)) {
                    if let Err(error) = input::buzz(id) {
                        wc_core::log!("não foi possível vibrar o controle: {error}");
                    }
                }
            }
        })
        .inspect_err(|error| wc_core::log!("sem vibração: {error}"))
        .ok()?;
    Some(requests)
}

fn window(id: WindowId) -> HWND {
    HWND(id.0 as *mut _)
}

impl HubSystem for WindowsHub {
    fn game_bar_on_controller(&self) -> bool {
        gamebar::opens_with_the_controller()
    }

    fn set_game_bar_button(&self, on: bool) -> io::Result<()> {
        gamebar::set(on)
    }

    fn block_keyboard(&self, block: bool) {
        BLOCK.store(block, Ordering::Relaxed);
    }

    fn type_char(&self, letter: char) {
        let mut units = [0; 2];
        let inputs: Vec<INPUT> = letter
            .encode_utf16(&mut units)
            .iter()
            .flat_map(|&unit| {
                [
                    keyboard_input(0, unit, KEYEVENTF_UNICODE),
                    keyboard_input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
                ]
            })
            .collect();
        send(&inputs);
    }

    fn tap(&self, key: u16, modifiers: &[u16]) {
        let down = |key| keyboard_input(key, 0, flags_of(key));
        let up = |key| keyboard_input(key, 0, flags_of(key) | KEYEVENTF_KEYUP);
        let mut inputs: Vec<INPUT> = modifiers.iter().map(|&key| down(key)).collect();
        inputs.push(down(key));
        inputs.push(up(key));
        inputs.extend(modifiers.iter().rev().map(|&key| up(key)));
        send(&inputs);
    }

    fn mouse_button(&self, right: bool, down: bool) {
        let flags = match (right, down) {
            (false, true) => MOUSEEVENTF_LEFTDOWN,
            (false, false) => MOUSEEVENTF_LEFTUP,
            (true, true) => MOUSEEVENTF_RIGHTDOWN,
            (true, false) => MOUSEEVENTF_RIGHTUP,
        };
        send(&[INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        }]);
    }

    fn screen(&self) -> Screen {
        // SAFETY: os ponteiros valem durante as chamadas.
        unsafe {
            let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                wc_core::log!("monitor desconhecido; usando 1920x1080");
                return Screen {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1080,
                    scale: 1.,
                };
            }
            let (mut dpi, mut vertical) = (96, 96);
            if let Err(error) =
                GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical)
            {
                wc_core::log!("escala do monitor desconhecida: {error}");
            }
            let area = info.rcMonitor;
            Screen {
                x: area.left,
                y: area.top,
                width: area.right - area.left,
                height: area.bottom - area.top,
                scale: dpi as f32 / 96.,
            }
        }
    }

    fn overlay(&self, id: WindowId, area: Screen) {
        let handle = window(id);
        // SAFETY: a janela é do próprio app; uma falha não tem efeito além dela.
        unsafe {
            SetWindowLongPtrW(handle, GWL_STYLE, (WS_POPUP.0 | WS_VISIBLE.0) as isize);
            let style = GetWindowLongPtrW(handle, GWL_EXSTYLE)
                | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize;
            SetWindowLongPtrW(handle, GWL_EXSTYLE, style);
            if let Err(error) = SetWindowPos(
                handle,
                Some(HWND_TOPMOST),
                area.x,
                area.y,
                area.width,
                area.height,
                SWP_NOACTIVATE | SWP_FRAMECHANGED,
            ) {
                wc_core::log!("não foi possível posicionar o HUB: {error}");
            }
        }
    }

    fn rumble(&self, id: Option<&str>, muted: &[String]) {
        let mut ids = match id {
            Some(id) => vec![id.to_string()],
            None => TOUCHED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        };
        ids.retain(|id| !muted.contains(id));
        if let Some(motors) = &self.motors
            && !ids.is_empty()
        {
            // Fila cheia: já há uma vibração a caminho.
            let _ = motors.try_send(ids);
        }
    }

    fn controller_cursor(&self, visible: bool) {
        if let Some(mover) = &self.mover {
            cursor::show(visible, mover);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_official_xbox_reading_loads() {
        let mut xinput = XInput::load().unwrap();
        let mut state = PadState::default();
        xinput.add_to(&mut state);
        // Visível com `-- --nocapture`: os lugares que responderam.
        let answered = xinput.retry.iter().filter(|&&at| at <= Instant::now());
        println!("controles pelo XInput: {}", answered.count());
    }
}
