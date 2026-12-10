//! O lado Windows do HUB: lê os controles em segundo plano, observa o teclado
//! físico, digita, move o ponteiro e prepara as janelas sobrepostas.

#![allow(unsafe_code)] // Só há APIs do Win32 para isso.

use std::{
    collections::HashMap,
    io,
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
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
            MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL,
            MOUSEINPUT, SendInput, VIRTUAL_KEY,
        },
        WindowsAndMessaging::{
            CallNextHookEx, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetMessageW,
            GetWindowLongPtrW, HWND_TOPMOST, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LWA_ALPHA, MSG,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SetLayeredWindowAttributes, SetWindowLongPtrW,
            SetWindowPos, SetWindowsHookExW, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
            WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
            WS_VISIBLE,
        },
    },
};

use windows::core::{PCSTR, w};

use crate::{
    controllers::{DeviceWatch, WindowsControllers, is_busy},
    cursor, gamebar, input, windows_list,
};

/// Intervalo da leitura dos controles.
const POLL: Duration = Duration::from_millis(10);
/// Parado, só os atalhos importam: um quadro por leitura basta.
const IDLE_POLL: Duration = Duration::from_millis(16);
/// Um aparelho chega em várias partes; a procura espera todas.
const SETTLE: Duration = Duration::from_millis(700);
const SONY: u16 = 0x054c;

static EVENTS: OnceLock<Sender<HubInput>> = OnceLock::new();
static BLOCK: AtomicBool = AtomicBool::new(false);
/// Há algo na tela ou um atalho sendo gravado.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Um bit por tecla virtual: as que fazem parte de algum atalho.
static WATCHED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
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

/// Procura os controles quando um dispositivo entra ou sai, sem atrasar a
/// leitura. Sem o aviso do Windows, procura de tempos em tempos.
fn scan(found: &mpsc::Sender<Vec<Controller>>) {
    let (changed, changes) = async_channel::bounded(1);
    let watch = DeviceWatch::start(changed)
        .inspect_err(|error| wc_core::log!("HUB sem aviso de controles novos: {error}"))
        .ok();
    loop {
        match WindowsControllers.list() {
            Ok(list) => {
                if found.send(list).is_err() {
                    break;
                }
            }
            Err(error) => wc_core::log!("HUB sem a lista de controles: {error}"),
        }
        if watch.is_some() {
            if changes.recv_blocking().is_err() {
                break;
            }
            thread::sleep(SETTLE);
            // O que chegou durante a espera entra nesta mesma procura.
            while changes.try_recv().is_ok() {}
        } else {
            thread::sleep(Duration::from_secs(10));
        }
    }
}

fn read_pads(events: &Sender<HubInput>, found: &mpsc::Receiver<Vec<Controller>>) {
    // Pelo identificador: o leitor e se é da Sony.
    let mut open: HashMap<String, (Box<dyn LiveInput>, bool)> = HashMap::new();
    let mut known: Vec<Controller> = Vec::new();
    let mut last = PadState::default();
    let mut xinput = XInput::load();
    // O que os leitores abertos atendem: `None` obriga a revisá-los.
    let mut serving: Option<bool> = None;
    // Quando tentar de novo um leitor que falhou.
    let mut retry: Option<Instant> = None;
    while !events.is_closed() {
        let active = ACTIVE.load(Ordering::Relaxed);
        if let Some(list) = found.try_iter().last() {
            known = list;
            serving = None;
        }
        // Um controle sendo silenciado precisa estar fechado.
        open.retain(|id, _| !is_busy(id));
        if retry.is_some_and(|at| Instant::now() >= at) {
            retry = None;
            serving = None;
        }
        if serving != Some(active) {
            serving = Some(active);
            // Parado, os de Xbox são lidos só pelo XInput: o app não mantém o
            // aparelho aberto enquanto um jogo o usa.
            let through_xinput = |id: &str| !active && xinput.is_some() && input::is_xbox(id);
            open.retain(|id, _| {
                known.iter().any(|controller| controller.id == *id) && !through_xinput(id)
            });
            for controller in &known {
                if !open.contains_key(&controller.id)
                    && !is_busy(&controller.id)
                    && !through_xinput(&controller.id)
                    && let Ok(reader) = WindowsControllers.open(&controller.id)
                {
                    open.insert(controller.id.clone(), (reader, controller.vendor == SONY));
                }
            }
        }
        let mut state = PadState::default();
        // Quem falha sai e é tentado de novo daqui a pouco.
        let mut touched = Vec::new();
        let before = open.len();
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
        if open.len() < before {
            retry = Some(Instant::now() + Duration::from_secs(2));
        }
        // Mantém os de antes quando tudo é solto: um toque rápido ainda vibra.
        if !touched.is_empty() {
            *TOUCHED.lock().unwrap_or_else(PoisonError::into_inner) = touched;
        }
        // Soma-se à leitura por aparelho, que algum programa pode atrapalhar.
        if let Some(xinput) = &mut xinput {
            xinput.add_to(&mut state);
        }
        cursor::set_stick(state.right.x, state.right.y);
        // Parado, os analógicos não acordam a interface: só os botões.
        let changed = if active {
            state != last
        } else {
            state.held != last.held
        };
        if changed {
            last = state.clone();
            if events.send_blocking(HubInput::Pad(state)).is_err() {
                break;
            }
        }
        thread::sleep(if active { POLL } else { IDLE_POLL });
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
    windows_list::follow_focus();
    let mut message = MSG::default();
    // SAFETY: o ponteiro vale durante a chamada.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {}
}

/// O que chega aos programas mesmo com o teclado retido: o `Print Screen` e os
/// modificadores dos atalhos de captura (como o ShareX usa).
fn passes(key: u16) -> bool {
    const PRINT_SCREEN: u16 = 0x2c;
    key == PRINT_SCREEN || matches!(plain_key(key), 0x10..=0x12)
}

fn watched(key: u16) -> bool {
    let key = usize::from(key);
    WATCHED
        .get(key / 64)
        .is_some_and(|bits| bits.load(Ordering::Relaxed) & (1 << (key % 64)) != 0)
}

fn watch(keys: &[u16]) {
    let mut bits = [0u64; 4];
    for &key in keys {
        let key = usize::from(key);
        if let Some(word) = bits.get_mut(key / 64) {
            *word |= 1 << (key % 64);
        }
    }
    for (slot, word) in WATCHED.iter().zip(bits) {
        slot.store(word, Ordering::Relaxed);
    }
}

unsafe extern "system" fn key_event(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: com `code` não negativo, `lparam` aponta para esta estrutura.
        let event = unsafe { *(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // As teclas que o próprio teclado virtual digita são injetadas.
        // Parado, só as teclas dos atalhos saem daqui.
        if event.flags.0 & LLKHF_INJECTED.0 == 0
            && (ACTIVE.load(Ordering::Relaxed) || watched(plain_key(event.vkCode as u16)))
        {
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if let Some(events) = EVENTS.get() {
                // Sem esperar: o Windows desliga um gancho lento.
                let _ = events.try_send(HubInput::Key {
                    key: plain_key(event.vkCode as u16),
                    down,
                });
            }
            // Só o apertar é retido: soltar passa, para nada ficar preso.
            if down && BLOCK.load(Ordering::Relaxed) && !passes(event.vkCode as u16) {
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

/// Se um clique ou um pedido pode dar o foco à janela sobreposta.
fn set_focusable(handle: HWND, focusable: bool) {
    // SAFETY: a janela é do próprio app; uma que já fechou só devolve falha.
    unsafe {
        let style = GetWindowLongPtrW(handle, GWL_EXSTYLE);
        let flag = WS_EX_NOACTIVATE.0 as isize;
        let style = if focusable {
            style & !flag
        } else {
            style | flag
        };
        SetWindowLongPtrW(handle, GWL_EXSTYLE, style);
    }
}

impl HubSystem for WindowsHub {
    fn game_bar_on_controller(&self) -> bool {
        gamebar::opens_with_the_controller()
    }

    fn set_game_bar_button(&self, on: bool) -> io::Result<()> {
        gamebar::set(on)
    }

    fn listen(&self, everything: bool, keys: &[u16]) {
        watch(keys);
        ACTIVE.store(everything, Ordering::Relaxed);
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

    fn scroll(&self, delta: i32) {
        send(&[INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    // O Windows lê o número com sinal.
                    mouseData: delta as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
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

    fn overlay(&self, id: WindowId, area: Screen, click_through: bool) {
        let handle = window(id);
        // SAFETY: a janela é do próprio app; uma falha não tem efeito além dela.
        unsafe {
            SetWindowLongPtrW(handle, GWL_STYLE, (WS_POPUP.0 | WS_VISIBLE.0) as isize);
            let mut style = GetWindowLongPtrW(handle, GWL_EXSTYLE)
                | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize;
            if click_through {
                style |= (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize;
            }
            SetWindowLongPtrW(handle, GWL_EXSTYLE, style);
            // Sem isto, uma janela em camadas não é mostrada.
            if click_through
                && let Err(error) =
                    SetLayeredWindowAttributes(handle, Default::default(), u8::MAX, LWA_ALPHA)
            {
                wc_core::log!("o aviso pode não aparecer: {error}");
            }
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

    fn take_focus(&self, id: WindowId) {
        set_focusable(window(id), true);
        windows_list::borrow_focus(id.0);
    }

    fn return_focus(&self) {
        if let Some(holder) = windows_list::return_focus() {
            // Os cliques no teclado virtual não podem tirar o foco de ninguém.
            set_focusable(HWND(holder as *mut _), false);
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
    fn only_capture_keys_cross_the_blocked_keyboard() {
        // Print Screen, Ctrl e Shift dos dois lados e Alt.
        for key in [0x2c, 0xa2, 0xa3, 0xa0, 0xa4] {
            assert!(passes(key), "{key:#x}");
        }
        // Letras, Enter e Win continuam retidos.
        for key in [0x41, 0x0d, 0x5b] {
            assert!(!passes(key), "{key:#x}");
        }
    }

    #[test]
    fn only_the_shortcut_keys_are_watched() {
        watch(&[0x11, 0x4b, 0xff]);
        assert!(watched(0x11) && watched(0x4b) && watched(0xff));
        assert!(!watched(0x57) && !watched(0x300));
        watch(&[]);
        assert!(!watched(0x4b));
    }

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
