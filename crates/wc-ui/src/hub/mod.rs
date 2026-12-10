//! O HUB: decide o que está aberto, responde aos atalhos e aos botões, e move o
//! cursor. As janelas só desenham o estado daqui.

mod config;
mod grid;
mod menu;
mod mixer;
mod quick;
pub(crate) mod shortcuts;
mod tv;
mod tv_preferences;
mod view;

use std::{
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use async_channel::Receiver;
use gpui::{
    App, AppContext as _, Bounds, Context, Entity, Global, ScrollHandle, Subscription, Task,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px,
    size,
};
use wc_core::{
    hub::{Binding, Chord, HubAction, HubInput, HubSystem, PadButton, PadState, Screen},
    keyboard::{Key, Keyboard, Output, position},
    mixer::AudioMixer,
    recent::worth_keeping,
    screenshot::ScreenCapture,
    windows::{Reached, Step, Windows, columns, step},
};

use crate::{pages::screenshot_folder, settings::Settings, shell::native_window};
use view::HubView;

/// O passo das repetições.
const TICK: Duration = Duration::from_millis(16);
/// Segurar uma direção espera isto e então repete.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(80);
/// Quanto uma tecla continua acesa depois de apertada.
const FLASH: Duration = Duration::from_millis(140);
/// Tempo para o HUB sair da tela antes da captura.
const VANISH: Duration = Duration::from_millis(300);
/// Quanto o aviso do print fica na tela.
const NOTICE: Duration = Duration::from_millis(2500);
/// Sem nada apertado por este tempo, a gravação de um atalho é cancelada: pelo
/// controle não há outro jeito de desistir, já que qualquer botão pode ser a
/// escolha.
const RECORD_TIMEOUT: Duration = Duration::from_secs(5);
/// Quanto o analógico esquerdo precisa sair do centro para navegar.
const NAVIGATE: f32 = 0.55;
/// Altura do teclado quando ele abre sem o HUB.
const DOCK_HEIGHT: f32 = 534.;

/// Os botões das opções no alto do HUB.
const OPTIONS: usize = 6;

/// O que fica logo abaixo de uma opção do alto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Suboption {
    TvPreferences,
    Shortcuts,
}

/// A subopção da opção `option`, se ela tiver uma.
fn suboption(option: usize) -> Option<Suboption> {
    match option {
        2 => Some(Suboption::TvPreferences),
        4 => Some(Suboption::Shortcuts),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// O que se repete enquanto fica apertado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Move(Direction),
    Erase,
    CaretLeft,
    CaretRight,
}

struct GlobalHub(Entity<Hub>);

impl Global for GlobalHub {}

pub struct Hub {
    system: Rc<dyn HubSystem>,
    windows: Arc<dyn Windows>,
    screen: Arc<dyn ScreenCapture>,
    audio: Arc<dyn AudioMixer>,
    mixer: mixer::Mixer,
    quick: quick::Quick,
    tv: tv::Tv,
    /// O painel de atalhos.
    panel: Option<shortcuts::Panel>,
    /// A gravação já vê os botões: antes, espera soltar o que a iniciou.
    armed: bool,
    /// A última tecla escolhida não pôde ser um atalho.
    rejected: bool,
    expiring: Option<Task<()>>,
    /// O canal marcado no mixer.
    level: Option<usize>,
    /// A escolheu o canal: os lados mudam o volume dele.
    editing: bool,
    /// Escondido enquanto a tela é capturada.
    capturing: bool,
    /// O resultado do último print (se deu certo) e a tarefa que o apaga.
    notice: Option<(bool, Task<()>)>,
    grid: grid::Grid,
    /// A janela marcada na grade.
    tile: Option<usize>,
    /// Start está apertado sozinho: ao soltar, vale um Enter.
    enter_armed: bool,
    /// O popup de opções de uma janela.
    menu: Option<menu::WindowMenu>,
    /// A sugestão marcada, acima do teclado.
    chip: Option<usize>,
    chips: ScrollHandle,
    pad: PadState,
    pad_chord: Chord<PadButton>,
    key_chord: Chord<u16>,
    /// Esperando o usuário apertar a nova tecla: a ação e se é a secundária.
    recording: Option<(HubAction, bool)>,
    open: bool,
    keyboard: Option<Keyboard>,
    /// A opção do alto marcada. Sem ela, `tile` nem `level`, a navegação é no
    /// teclado.
    option: Option<usize>,
    /// A marcação desceu da opção para a subopção dela.
    below: bool,
    /// O painel de preferências do Controle de TV.
    tv_preferences: bool,
    /// O painel de configurações e a linha marcada nele.
    config: Option<usize>,
    config_flips: [usize; config::ITEMS],
    cursor: bool,
    /// Os botões do mouse que o controle mantém apertados: esquerdo e direito.
    clicking: [bool; 2],
    /// A tecla acesa (linha e coluna) e a tarefa que a apaga. Só uma: apertar
    /// outra apaga a anterior, sem deixar rastro.
    flashed: Option<((usize, usize), Task<()>)>,
    /// A janela do HUB e se ela cobre o monitor.
    window: Option<(WindowHandle<HubView>, bool)>,
    /// A janela do HUB está com o foco, para o jogo não receber o controle.
    focused: bool,
    /// A janela escolhida na grade, a trazer quando os botões forem soltos.
    leaving: Option<isize>,
    repeating: Option<(Held, Instant)>,
    ticking: Option<Task<()>>,
    _events: Task<()>,
    _settings: Subscription,
}

impl Hub {
    pub fn init(
        system: Rc<dyn HubSystem>,
        windows: Arc<dyn Windows>,
        screen: Arc<dyn ScreenCapture>,
        audio: Arc<dyn AudioMixer>,
        events: Receiver<HubInput>,
        cx: &mut App,
    ) {
        let hub = cx.new(|cx| {
            let events = cx.spawn(async move |this, cx| {
                while let Ok(event) = events.recv().await {
                    if this
                        .update(cx, |this: &mut Hub, cx| this.handle(event, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            });
            // Tema e idioma mudam o que as janelas desenham.
            let settings = cx.observe_global::<Settings>(|this: &mut Hub, cx| {
                this.sync_listening(cx);
                cx.notify();
            });
            Self {
                system,
                windows,
                screen,
                audio,
                mixer: mixer::Mixer::default(),
                quick: quick::Quick::default(),
                tv: tv::Tv::default(),
                panel: None,
                armed: true,
                rejected: false,
                expiring: None,
                level: None,
                editing: false,
                capturing: false,
                notice: None,
                grid: grid::Grid::default(),
                tile: None,
                enter_armed: false,
                menu: None,
                chip: None,
                chips: ScrollHandle::new(),
                pad: PadState::default(),
                pad_chord: Chord::default(),
                key_chord: Chord::default(),
                recording: None,
                open: false,
                keyboard: None,
                option: None,
                below: false,
                tv_preferences: false,
                config: None,
                config_flips: [0; config::ITEMS],
                cursor: false,
                clicking: [false; 2],
                flashed: None,
                window: None,
                focused: false,
                leaving: None,
                repeating: None,
                ticking: None,
                _events: events,
                _settings: settings,
            }
        });
        hub.update(cx, |hub, cx| hub.sync_listening(cx));
        cx.set_global(GlobalHub(hub));
    }

    pub fn global(cx: &App) -> Option<Entity<Hub>> {
        cx.try_global::<GlobalHub>().map(|hub| hub.0.clone())
    }

    /// O que o sistema oferece, para a opção da Game Bar nas configurações.
    pub fn system(&self) -> Rc<dyn HubSystem> {
        Rc::clone(&self.system)
    }

    pub fn recording(&self) -> Option<(HubAction, bool)> {
        self.recording
    }

    /// Passa a esperar a nova tecla de um atalho.
    pub fn record(&mut self, target: Option<(HubAction, bool)>, cx: &mut Context<Self>) {
        self.recording = target;
        self.armed = self.pad.held.is_empty();
        self.rejected = false;
        self.expiring = target.map(|_| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(RECORD_TIMEOUT).await;
                // A falha só ocorre se o HUB já foi destruído.
                let _ = this.update(cx, |this, cx| this.record(None, cx));
            })
        });
        self.pad_chord = Chord::default();
        self.key_chord = Chord::default();
        self.sync_block();
        self.sync_listening(cx);
        cx.notify();
    }

    fn showing(&self) -> bool {
        self.open || self.keyboard.is_some()
    }

    /// Ligado pelo usuário ou mostrado pelo modo TV.
    fn cursor_visible(&self) -> bool {
        self.cursor || self.tv.cursor
    }

    /// Com o teclado virtual aberto, o foco fica no programa que recebe o
    /// texto.
    fn wants_focus(&self) -> bool {
        self.open && self.keyboard.is_none() && !self.capturing
    }

    /// Diz ao sistema o quanto ler: tudo com algo na tela, senão só os atalhos.
    fn sync_listening(&mut self, cx: &App) {
        let everything = self.showing() || self.cursor || self.tv.on || self.recording.is_some();
        let shortcuts = &Settings::preferences(cx).shortcuts;
        let keys: Vec<u16> = HubAction::ALL
            .into_iter()
            .flat_map(|action| {
                let slots = shortcuts.slots(action);
                slots.primary.keys.iter().chain(&slots.secondary.keys)
            })
            .copied()
            .collect();
        // Soltar uma tecla pode não chegar mais: o conjunto recomeça do zero.
        if !everything {
            self.key_chord = Chord::default();
        }
        self.system.listen(everything, &keys);
    }

    fn sync_block(&self) {
        // Gravando, a tecla escolhida não deve agir em nada.
        self.system
            .block_keyboard(self.showing() || self.recording.is_some());
    }

    fn handle(&mut self, event: HubInput, cx: &mut Context<Self>) {
        match event {
            HubInput::Key { key, down } => {
                if down && key == 0x1b && (self.recording.is_some() || self.showing()) {
                    // Esc sempre sai: da gravação ou do HUB.
                    if self.recording.is_some() {
                        self.record(None, cx);
                    } else if self.panel.is_some() {
                        self.close_panel(cx);
                    } else if self.config.is_some() {
                        self.close_config(cx);
                    } else if self.tv_preferences {
                        self.close_tv_preferences(cx);
                    } else if self.menu.is_some() {
                        self.close_menu(cx);
                    } else {
                        self.close(cx);
                    }
                    return;
                }
                let done = if down {
                    self.key_chord.press(key);
                    let held = self.key_chord.held().to_vec();
                    if self.volume_pressed(
                        Binding {
                            keys: held,
                            pad: Vec::new(),
                        },
                        cx,
                    ) {
                        self.key_chord.consume();
                    }
                    None
                } else {
                    self.release_volume();
                    self.key_chord.release(key)
                };
                if let Some(keys) = done {
                    self.chord(
                        Binding {
                            keys,
                            pad: Vec::new(),
                        },
                        cx,
                    );
                }
            }
            HubInput::Pad(state) => {
                let before = std::mem::replace(&mut self.pad, state);
                let held = self.pad.held.clone();
                let combining = self.pad.holds(PadButton::LT) && !self.pad.holds(PadButton::Guide);
                if let Some(keyboard) = &mut self.keyboard {
                    keyboard.combine(combining);
                }
                if self.recording.is_some() && !self.armed {
                    self.armed = held.is_empty();
                } else if let Some(pad) = self.pad_chord.update(&held) {
                    self.chord(Binding::pad(&pad), cx);
                }
                // Volume age ao apertar e repete enquanto segurado.
                if held != before.held {
                    if self.volume_pressed(Binding::pad(&held), cx) {
                        self.pad_chord.consume();
                    } else {
                        self.release_volume();
                    }
                }
                // Com Guide apertado, é um atalho em andamento.
                if self.recording.is_none() && !self.pad.holds(PadButton::Guide) {
                    for &button in &held {
                        if !before.holds(button) {
                            self.pressed(button, cx);
                        }
                    }
                }
                self.sync_enter(&before, cx);
                self.sync_clicks();
                self.sync_tv(cx);
                self.sync_ticking(cx);
                // O foco esperava os botões serem soltos.
                if self.focused && !self.wants_focus() && self.pad.held.is_empty() {
                    let hub = cx.entity();
                    cx.defer(move |cx| sync_windows(&hub, cx));
                }
                // As dicas do teclado acendem com os botões.
                if self.showing() {
                    cx.notify();
                }
            }
        }
    }

    /// Start dá Enter no teclado virtual. Vale ao soltar, porque Start também
    /// faz parte de atalhos como Select + Start.
    fn sync_enter(&mut self, before: &PadState, cx: &mut Context<Self>) {
        let (armed, enter) = start_press(self.enter_armed, before, &self.pad);
        self.enter_armed = armed;
        if enter && self.keyboard.is_some() && self.menu.is_none() && self.recording.is_none() {
            self.shortcut_key(0x0d, cx);
        }
    }

    /// RT segura o botão esquerdo do mouse e LT o direito, para clicar e
    /// arrastar, enquanto o cursor do controle está na tela.
    fn sync_clicks(&mut self) {
        let enabled = self.cursor_visible() && self.recording.is_none();
        for (side, trigger) in [PadButton::RT, PadButton::LT].into_iter().enumerate() {
            let combines = trigger == PadButton::LT && self.keyboard.is_some();
            let down = clicking(
                self.clicking[side],
                enabled && !combines,
                &self.pad,
                trigger,
            );
            if down != self.clicking[side] {
                self.clicking[side] = down;
                self.system.mouse_button(side == 1, down);
            }
        }
    }

    /// Se o que está apertado é um atalho de volume, age já.
    fn volume_pressed(&mut self, held: Binding, cx: &mut Context<Self>) -> bool {
        if self.recording.is_some() {
            return false;
        }
        match Settings::preferences(cx).shortcuts.action(&held) {
            Some(action) if quick::is_volume(action) => {
                self.hold_volume(action, cx);
                true
            }
            _ => false,
        }
    }

    /// Abre o HUB com a grade ou o mixer marcado; de novo, fecha.
    fn open_at(&mut self, mixer: bool, cx: &mut Context<Self>) {
        let there = if mixer {
            self.level.is_some()
        } else {
            self.tile.is_some()
        };
        if self.open && there {
            self.close(cx);
            return;
        }
        if !self.open {
            self.toggle_hub(cx);
        }
        self.option = None;
        self.chip = None;
        self.menu = None;
        self.editing = false;
        self.tile = (!mixer).then_some(0);
        self.level = mixer.then_some(0);
        cx.notify();
    }

    fn chord(&mut self, binding: Binding, cx: &mut Context<Self>) {
        if let Some((action, secondary)) = self.recording {
            let refused = binding.is_navigation_alone();
            if !refused {
                Settings::set_shortcut(action, secondary, binding, cx);
            }
            self.record(None, cx);
            self.rejected = refused;
            return;
        }
        let action = Settings::preferences(cx).shortcuts.action(&binding);
        if let Some(action) = action {
            wc_core::log!("atalho do HUB: {action:?} ({})", binding.label());
        }
        match action {
            Some(HubAction::Hub) => self.toggle_hub(cx),
            Some(HubAction::Keyboard) => self.toggle_keyboard(cx),
            Some(HubAction::Cursor) => self.toggle_cursor(cx),
            Some(HubAction::Grid) => self.open_at(false, cx),
            Some(HubAction::Mixer) => self.open_at(true, cx),
            Some(HubAction::CloseApp) => self.close_app(cx),
            Some(HubAction::SwitchApp) => self.switch_app(cx),
            // Os de volume já agiram ao apertar.
            Some(
                HubAction::VolumeUp
                | HubAction::VolumeDown
                | HubAction::AppVolumeUp
                | HubAction::AppVolumeDown,
            )
            | None => {}
        }
    }

    fn toggle_hub(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.close(cx);
        } else {
            self.open = true;
            self.leaving = None;
            self.option = self.keyboard.is_none().then_some(0);
            self.below = false;
            self.tile = None;
            self.fit_grid(cx);
            self.watch_windows(cx);
            self.watch_audio(cx);
            self.level = None;
            self.refresh(cx);
        }
    }

    /// Quantas colunas a grade tem nesta tela.
    fn fit_grid(&mut self, cx: &App) {
        let screen = self.system.screen();
        // O mixer ocupa a direita.
        let width = screen.width as f32 / screen.scale - mixer::WIDTH;
        self.grid.columns = columns(width, Settings::preferences(cx).hub_columns);
    }

    /// Guarda a palavra que ficou por terminar quando o teclado fecha.
    fn keep_last_word(&self, cx: &mut Context<Self>) {
        let word = self
            .keyboard
            .as_ref()
            .and_then(|keyboard| worth_keeping(&keyboard.typed, &Output::Close));
        if let Some(word) = word {
            Settings::remember(word, cx);
        }
    }

    fn toggle_keyboard(&mut self, cx: &mut Context<Self>) {
        self.keep_last_word(cx);
        self.chip = None;
        if self.keyboard.take().is_none() {
            self.chips.scroll_to_item(0);
            self.keyboard = Some(Keyboard::new());
            self.option = None;
            self.tile = None;
            self.level = None;
        } else if self.open && self.tile.is_none() && self.level.is_none() {
            self.option = Some(0);
        }
        self.refresh(cx);
    }

    fn toggle_cursor(&mut self, cx: &mut Context<Self>) {
        self.cursor = !self.cursor;
        self.system.controller_cursor(self.cursor_visible());
        self.sync_clicks();
        self.refresh(cx);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        self.tile = None;
        self.grid.clear(cx);
        self.panel = None;
        self.tv_preferences = false;
        self.config = None;
        self.mixer.clear(cx);
        self.level = None;
        self.menu = None;
        self.keep_last_word(cx);
        self.chip = None;
        self.keyboard = None;
        self.repeating = None;
        self.refresh(cx);
    }

    /// Um botão que acabou de ser apertado, com o HUB ou o teclado na tela.
    fn pressed(&mut self, button: PadButton, cx: &mut Context<Self>) {
        if !self.showing() {
            return;
        }
        if self.panel.is_some() {
            match self.held_of(button) {
                Some(held) => {
                    self.repeating = Some((held, Instant::now() + REPEAT_AFTER));
                    self.repeat(held, cx);
                }
                None => self.panel_button(button, cx),
            }
            return;
        }
        if self.config.is_some() {
            match self.held_of(button) {
                Some(held) => {
                    self.repeating = Some((held, Instant::now() + REPEAT_AFTER));
                    self.repeat(held, cx);
                }
                None => self.config_button(button, cx),
            }
            return;
        }
        if self.tv_preferences {
            match self.held_of(button) {
                Some(held) => {
                    self.repeating = Some((held, Instant::now() + REPEAT_AFTER));
                    self.repeat(held, cx);
                }
                None => self.tv_preferences_button(button, cx),
            }
            return;
        }
        // Com o popup aberto, só ele responde.
        if self.menu.is_some() && !matches!(button, PadButton::Up | PadButton::Down) {
            match button {
                PadButton::A => self.choose_menu(None, cx),
                PadButton::B => self.close_menu(cx),
                _ => {}
            }
            return;
        }
        // Sem o teclado, LB e RB vão direto às ações do alto, de onde estiver.
        if self.keyboard.is_none() && matches!(button, PadButton::LB | PadButton::RB) {
            let forward = button == PadButton::RB;
            self.tile = None;
            self.chip = None;
            self.level = None;
            self.option = Some(shoulder(self.option, forward));
            self.below = false;
            cx.notify();
            return;
        }
        if button == PadButton::X && self.tile.is_some() {
            self.open_menu(cx);
            return;
        }
        if let Some(held) = self.held_of(button) {
            self.repeating = Some((held, Instant::now() + REPEAT_AFTER));
            self.repeat(held, cx);
            return;
        }
        match button {
            PadButton::A => match (self.option, self.tile) {
                (Some(option), _) => match suboption(option).filter(|_| self.below) {
                    Some(below) => self.choose_below(below, cx),
                    None => self.choose(option, cx),
                },
                (None, Some(tile)) => self.switch_to(tile, cx),
                // No mixer, A escolhe o canal para ajustar, e de novo o solta.
                (None, None) if self.level.is_some() => {
                    self.editing = !self.editing;
                    cx.notify();
                }
                (None, None) if self.chip.is_some() => {
                    if let Some(chip) = self.chip {
                        self.use_recent(chip, cx);
                    }
                }
                (None, None) => {
                    if let Some(keyboard) = &mut self.keyboard {
                        let at = (keyboard.row, keyboard.column);
                        let output = keyboard.press();
                        self.flash(at, cx);
                        self.output(output, cx);
                    }
                }
            },
            PadButton::B => {
                // Ajustando, B só solta o canal: o volume fica como está. Sem
                // ajustar, volta do mixer para as ações.
                if self.level.is_some() {
                    if self.editing {
                        self.editing = false;
                    } else {
                        self.level = None;
                        self.option = Some(OPTIONS - 1);
                    }
                    cx.notify();
                } else if self.keyboard.is_some() {
                    self.toggle_keyboard(cx);
                } else {
                    self.close(cx);
                }
            }
            PadButton::Y => {
                if let Some(keyboard) = &mut self.keyboard {
                    keyboard.shift = !keyboard.shift;
                    if let Some(at) = position(|key| key == Key::Shift) {
                        self.flash(at, cx);
                    }
                    self.buzz(cx);
                }
            }
            _ => {}
        }
    }

    fn held_of(&self, button: PadButton) -> Option<Held> {
        if self.panel.is_some() || self.tv_preferences || self.config.is_some() {
            return Some(Held::Move(match button {
                PadButton::Up => Direction::Up,
                PadButton::Down => Direction::Down,
                PadButton::Left => Direction::Left,
                PadButton::Right => Direction::Right,
                _ => return None,
            }));
        }
        if self.menu.is_some() && !matches!(button, PadButton::Up | PadButton::Down) {
            return None;
        }
        Some(match button {
            PadButton::Up => Held::Move(Direction::Up),
            PadButton::Down => Held::Move(Direction::Down),
            PadButton::Left => Held::Move(Direction::Left),
            PadButton::Right => Held::Move(Direction::Right),
            // Na grade, X abre as opções da janela.
            PadButton::X if self.keyboard.is_some() && self.tile.is_none() => Held::Erase,
            PadButton::LB if self.keyboard.is_some() => Held::CaretLeft,
            PadButton::RB if self.keyboard.is_some() => Held::CaretRight,
            _ => return None,
        })
    }

    /// O que está segurado agora: um botão ou o analógico esquerdo.
    fn holding(&self) -> Option<Held> {
        // Gravando, os botões são a escolha, e não navegação.
        if !self.showing() || self.pad.holds(PadButton::Guide) || self.recording.is_some() {
            return None;
        }
        let stick = self.pad.left;
        self.pad
            .held
            .iter()
            .find_map(|&button| self.held_of(button))
            .or_else(|| {
                let direction = if stick.x.abs() > stick.y.abs() && stick.x.abs() > NAVIGATE {
                    if stick.x > 0. {
                        Direction::Right
                    } else {
                        Direction::Left
                    }
                } else if stick.y.abs() > NAVIGATE {
                    if stick.y > 0. {
                        Direction::Up
                    } else {
                        Direction::Down
                    }
                } else {
                    return None;
                };
                Some(Held::Move(direction))
            })
    }

    fn repeat(&mut self, held: Held, cx: &mut Context<Self>) {
        match held {
            Held::Move(direction) if self.config.is_some() => self.config_move(direction, cx),
            // No painel do Controle de TV, só os lados fazem algo.
            Held::Move(direction) if self.tv_preferences => {
                if matches!(direction, Direction::Left | Direction::Right) {
                    self.nudge_scroll_speed(direction == Direction::Right, cx);
                }
            }
            Held::Move(direction @ (Direction::Left | Direction::Right))
                if self.level.is_some() && self.editing && self.menu.is_none() =>
            {
                self.nudge_volume(direction == Direction::Right, cx);
            }
            Held::Move(direction) => self.navigate(direction, cx),
            Held::Erase => self.shortcut_key(0x08, cx),
            Held::CaretLeft => self.shortcut_key(0x25, cx),
            Held::CaretRight => self.shortcut_key(0x27, cx),
        }
        cx.notify();
    }

    /// Um atalho do controle que vale por uma tecla: X, LB e RB.
    fn shortcut_key(&mut self, code: u16, cx: &mut Context<Self>) {
        if let Some(at) = position(|key| matches!(key, Key::Code(other, _) if other == code)) {
            self.flash(at, cx);
        }
        self.output(
            Output::Tap {
                key: code,
                modifiers: Vec::new(),
            },
            cx,
        );
    }

    /// Acende uma tecla do teclado por um instante.
    fn flash(&mut self, at: (usize, usize), cx: &mut Context<Self>) {
        let off = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH).await;
            // A falha só ocorre se o HUB já foi destruído.
            let _ = this.update(cx, |this, cx| {
                this.flashed = None;
                cx.notify();
            });
        });
        self.flashed = Some((at, off));
        cx.notify();
    }

    fn buzz(&self, cx: &App) {
        self.system
            .rumble(None, &Settings::preferences(cx).muted_vibration);
    }

    /// Uma vibração de amostra, ao ligar a opção de um controle.
    pub fn buzz_controller(&self, id: &str) {
        self.system.rumble(Some(id), &[]);
    }

    /// De cima para baixo: as opções, a grade de janelas e o teclado.
    fn navigate(&mut self, direction: Direction, cx: &App) {
        if let Some(panel) = &mut self.panel {
            self.rejected = false;
            panel.step(direction);
            return;
        }
        if let Some(menu) = &mut self.menu {
            menu.step(direction);
            return;
        }
        let count = self.grid.windows.len();
        let suggestions = suggestions(cx);
        let channels = self.mixer.channels.len();
        if let Some(level) = self.level {
            match direction {
                // Ajustando, o foco não sai do canal.
                _ if self.editing => {}
                Direction::Left => {
                    self.level = None;
                    self.option = Some(OPTIONS - 1);
                }
                Direction::Up if level == 0 => {
                    self.level = None;
                    self.option = Some(0);
                }
                Direction::Up => self.level = Some(level - 1),
                Direction::Down if level + 1 < channels => self.level = Some(level + 1),
                Direction::Down if self.keyboard.is_some() => self.level = None,
                Direction::Down | Direction::Right => {}
            }
        } else if let Some(option) = self.option {
            let below = std::mem::take(&mut self.below);
            match direction {
                // Para baixo, a subopção vem antes das janelas.
                Direction::Down if !below && suboption(option).is_some() => self.below = true,
                Direction::Up if below => {}
                // À esquerda da primeira opção estão as janelas.
                Direction::Left if option == 0 && count > 0 => {
                    self.option = None;
                    self.tile = Some(0);
                }
                Direction::Left => self.option = Some(option.saturating_sub(1)),
                // À direita da última ação está o mixer.
                Direction::Right if option + 1 == OPTIONS && channels > 0 => {
                    self.option = None;
                    self.level = Some(0);
                    self.editing = false;
                }
                Direction::Right => self.option = Some((option + 1).min(OPTIONS - 1)),
                Direction::Down if count > 0 => {
                    self.option = None;
                    self.tile = Some(0);
                }
                Direction::Down if self.keyboard.is_some() => self.option = None,
                _ => {}
            }
        } else if let Some(tile) = self.tile {
            let toward = match direction {
                Direction::Up => Step::Up,
                Direction::Down => Step::Down,
                Direction::Left => Step::Left,
                Direction::Right => Step::Right,
            };
            match step(tile, count, self.grid.columns, toward) {
                Reached::Tile(next) => self.tile = Some(next),
                Reached::Above => {
                    self.tile = None;
                    self.option = Some(0);
                }
                Reached::Below if self.keyboard.is_some() => self.tile = None,
                Reached::Below => {}
                // À direita da última coluna estão as ações.
                Reached::Beside => {
                    self.tile = None;
                    self.option = Some(0);
                }
            }
        } else if let Some(chip) = self.chip {
            match direction {
                Direction::Left => self.chip = Some(chip.saturating_sub(1)),
                Direction::Right => {
                    self.chip = Some((chip + 1).min(suggestions.saturating_sub(1)));
                }
                Direction::Down => self.chip = None,
                Direction::Up if self.open => {
                    self.chip = None;
                    match count.checked_sub(1) {
                        Some(last) => self.tile = Some(last),
                        None => self.option = Some(0),
                    }
                }
                Direction::Up => {}
            }
        } else if let Some(keyboard) = &mut self.keyboard {
            match direction {
                Direction::Left => keyboard.sideways(-1),
                Direction::Right => keyboard.sideways(1),
                Direction::Down => {
                    keyboard.vertical(true);
                }
                Direction::Up => {
                    // Acima da primeira linha vêm as sugestões, a grade e as
                    // opções.
                    if !keyboard.vertical(false) {
                        if suggestions > 0 {
                            self.chip = Some(0);
                        } else if self.open {
                            match count.checked_sub(1) {
                                Some(last) => self.tile = Some(last),
                                None => self.option = Some(0),
                            }
                        }
                    }
                }
            }
        }
        if let Some(level) = self.level {
            self.mixer.scroll.scroll_to_item(level);
        }
        if let Some(chip) = self.chip {
            self.chips.scroll_to_item(chip);
        }
        if let Some(tile) = self.tile {
            self.grid
                .scroll
                .scroll_to_item(tile / self.grid.columns.max(1));
        }
    }

    /// Tira o HUB da tela, captura o monitor e o traz de volta.
    fn take_screenshot(&mut self, cx: &mut Context<Self>) {
        if self.capturing {
            return;
        }
        let Some(folder) = screenshot_folder(self.screen.as_ref(), cx) else {
            wc_core::log!("sem pasta para salvar o print");
            return;
        };
        let (screen, area) = (Arc::clone(&self.screen), self.system.screen());
        self.capturing = true;
        self.notice = None;
        self.refresh(cx);
        cx.spawn(async move |this, cx| {
            // A janela só sai depois que os botões são soltos.
            while this
                .read_with(cx, |this, _| this.window.is_some())
                .unwrap_or(false)
            {
                cx.background_executor().timer(TICK).await;
            }
            cx.background_executor().timer(VANISH).await;
            let result = cx
                .background_spawn(async move { screen.capture(area, &folder) })
                .await;
            if let Err(error) = &result {
                wc_core::log!("não foi possível salvar o print: {error}");
            }
            // A falha só ocorre se o HUB já foi destruído.
            let _ = this.update(cx, |this, cx| {
                this.capturing = false;
                let off = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(NOTICE).await;
                    let _ = this.update(cx, |this, cx| {
                        this.notice = None;
                        cx.notify();
                    });
                });
                this.notice = Some((result.is_ok(), off));
                this.refresh(cx);
            });
        })
        .detach();
    }

    /// Repete uma sugestão; ela passa a ser a mais recente.
    fn use_recent(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(item) = Settings::preferences(cx).recents.get(at).cloned() else {
            return;
        };
        for output in item.outputs() {
            if let Some(keyboard) = &mut self.keyboard {
                keyboard.typed.apply(&output);
            }
            match output {
                Output::Char(letter) => self.system.type_char(letter),
                Output::Tap { key, modifiers } => self.system.tap(key, &modifiers),
                Output::Close | Output::Nothing => {}
            }
        }
        Settings::remember(item, cx);
        self.chip = self.chip.map(|_| 0);
        self.chips.scroll_to_item(0);
        self.buzz(cx);
        cx.notify();
    }

    fn choose_below(&mut self, below: Suboption, cx: &mut Context<Self>) {
        match below {
            Suboption::TvPreferences => self.open_tv_preferences(cx),
            Suboption::Shortcuts => self.open_panel(cx),
        }
    }

    /// Uma das opções do alto: teclado, cursor, controle de TV, print,
    /// configurações ou fechar.
    fn choose(&mut self, option: usize, cx: &mut Context<Self>) {
        match option {
            0 => self.toggle_keyboard(cx),
            1 => self.toggle_cursor(cx),
            2 => self.toggle_tv(cx),
            3 => self.take_screenshot(cx),
            4 => self.open_config(cx),
            _ => self.close(cx),
        }
    }

    /// Um clique do mouse numa tecla do teclado virtual.
    fn click_key(&mut self, row: usize, column: usize, key: Key, cx: &mut Context<Self>) {
        if let Some(keyboard) = &mut self.keyboard {
            (keyboard.row, keyboard.column) = (row, column);
            self.option = None;
            self.tile = None;
            self.chip = None;
            self.level = None;
            let output = keyboard.activate(key);
            self.flash((row, column), cx);
            self.output(output, cx);
        }
    }

    fn output(&mut self, output: Output, cx: &mut Context<Self>) {
        // O fechamento guarda a palavra pelo próprio `toggle_keyboard`.
        let keep = self
            .keyboard
            .as_ref()
            .filter(|_| output != Output::Close)
            .and_then(|keyboard| worth_keeping(&keyboard.typed, &output));
        if let Some(item) = keep {
            Settings::remember(item, cx);
        }
        if let Some(keyboard) = &mut self.keyboard {
            keyboard.typed.apply(&output);
        }
        self.buzz(cx);
        match output {
            Output::Char(letter) => self.system.type_char(letter),
            Output::Tap { key, modifiers } => self.system.tap(key, &modifiers),
            Output::Close => self.toggle_keyboard(cx),
            Output::Nothing => {}
        }
        cx.notify();
    }

    /// Aplica o estado: retém ou solta o teclado e acerta as janelas.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.sync_block();
        self.sync_listening(cx);
        // Abrir ou fechar o HUB pausa ou retoma o modo TV.
        self.sync_tv(cx);
        // Uma janela é desenhada ao abrir, e o desenho lê o HUB: elas só podem
        // ser abertas depois que esta alteração terminar.
        let hub = cx.entity();
        cx.defer(move |cx| sync_windows(&hub, cx));
        self.sync_ticking(cx);
        cx.notify();
    }

    /// O relógio só anda enquanto há o que repetir.
    fn sync_ticking(&mut self, cx: &mut Context<Self>) {
        let needed = self.holding().is_some();
        if !needed {
            self.repeating = None;
            self.ticking = None;
        } else if self.ticking.is_none() {
            self.ticking = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    if this
                        .update(cx, |this, cx| this.tick(Instant::now(), cx))
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        }
    }

    fn tick(&mut self, now: Instant, cx: &mut Context<Self>) {
        match (self.holding(), self.repeating) {
            (Some(held), Some((current, due))) if held == current => {
                if now >= due {
                    self.repeating = Some((held, now + REPEAT_EVERY));
                    self.repeat(held, cx);
                }
            }
            // Uma direção nova do analógico age na hora.
            (Some(held), _) => {
                self.repeating = Some((held, now + REPEAT_AFTER));
                self.repeat(held, cx);
            }
            (None, _) => self.repeating = None,
        }
    }
}

/// A ação marcada depois de LB ou RB. Vindo de fora, entra pela ponta do lado
/// apertado; já nelas, anda dando a volta.
fn shoulder(option: Option<usize>, forward: bool) -> usize {
    match option {
        None if forward => 0,
        None => OPTIONS - 1,
        Some(at) if forward => (at + 1) % OPTIONS,
        Some(at) => (at + OPTIONS - 1) % OPTIONS,
    }
}

/// Acompanha o Start: se continua valendo como Enter e se acabou de ser solto
/// valendo. Com Select ou Guide no meio, era um atalho.
fn start_press(armed: bool, before: &PadState, now: &PadState) -> (bool, bool) {
    let combined = now.holds(PadButton::Select) || now.holds(PadButton::Guide);
    let held = now.holds(PadButton::Start);
    if !before.holds(PadButton::Start) {
        return (held && !combined, false);
    }
    if held {
        (armed && !combined, false)
    } else {
        (false, armed && !combined)
    }
}

/// Quantas sugestões há para mostrar.
fn suggestions(cx: &App) -> usize {
    let preferences = Settings::preferences(cx);
    if preferences.recent_suggestions {
        preferences.recents.len()
    } else {
        0
    }
}

/// Se o botão do mouse de um gatilho deve estar apertado. Começar com Guide
/// apertado é um atalho (Guide + RT), não um clique.
fn clicking(down: bool, enabled: bool, pad: &PadState, trigger: PadButton) -> bool {
    enabled && pad.holds(trigger) && (down || !pad.holds(PadButton::Guide))
}

/// O que fazer com o foco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Take,
    Return,
    /// Devolver com um botão apertado entregaria o aperto ao jogo.
    Wait,
    Keep,
}

fn focus_step(focused: bool, wanted: bool, released: bool) -> Focus {
    match (focused, wanted) {
        (false, true) => Focus::Take,
        (true, false) if released => Focus::Return,
        (true, false) => Focus::Wait,
        _ => Focus::Keep,
    }
}

/// Abre, troca ou fecha as janelas conforme o estado, e move o foco. Chamada
/// fora de qualquer alteração do HUB.
fn sync_windows(hub: &Entity<Hub>, cx: &mut App) {
    let state = hub.read(cx);
    let system = Rc::clone(&state.system);
    let wanted = (state.showing() && !state.capturing).then_some(state.open);
    let current = state.window;
    let focus = focus_step(
        state.focused,
        state.wants_focus(),
        state.pad.held.is_empty(),
    );
    // Até lá, a janela continua na tela, com o foco.
    if focus == Focus::Wait {
        return;
    }
    let windows = Arc::clone(&state.windows);
    if let Some(id) = hub.update(cx, |hub, _| hub.leaving.take()) {
        windows.activate(id);
    }
    if focus == Focus::Return {
        system.return_focus();
        hub.update(cx, |hub, _| hub.focused = false);
    }

    if current.map(|(_, full)| full) != wanted {
        if let Some((window, _)) = current {
            // Falha apenas se a janela já foi fechada.
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
        let opened = wanted.and_then(|full| open_hub(hub, system.as_ref(), full, cx));
        hub.update(cx, |hub, cx| {
            hub.window = opened;
            // Sem janela não há como fechar: o teclado não pode ficar retido.
            if opened.is_none() && wanted.is_some() {
                hub.open = false;
                hub.keyboard = None;
                hub.sync_block();
                cx.notify();
            }
        });
    }

    if focus == Focus::Take
        && let Some((window, _)) = hub.read(cx).window
    {
        match window.update(cx, |_, window, _| native_window(window)) {
            Ok(Some(id)) => {
                system.take_focus(id);
                hub.update(cx, |hub, _| hub.focused = true);
            }
            _ => wc_core::log!("o HUB ficou sem o foco: o jogo ainda recebe o controle"),
        }
    }
}

fn open_hub(
    hub: &Entity<Hub>,
    system: &dyn HubSystem,
    full: bool,
    cx: &mut App,
) -> Option<(WindowHandle<HubView>, bool)> {
    let mut area = system.screen();
    if !full {
        // Só a faixa de baixo, para o resto da tela continuar clicável.
        let height = ((DOCK_HEIGHT * area.scale) as i32).min(area.height);
        area.y += area.height - height;
        area.height = height;
    }
    let hub = hub.clone();
    let opened = cx.open_window(overlay_options(area), |_, cx| {
        cx.new(|cx| HubView::new(hub, cx))
    });
    match opened {
        Ok(window) => {
            match window.update(cx, |_, window, _| native_window(window)) {
                Ok(Some(id)) => system.overlay(id, area, false),
                _ => wc_core::log!("o HUB abriu sem ficar por cima das outras janelas"),
            }
            Some((window, full))
        }
        Err(error) => {
            wc_core::log!("não foi possível abrir o HUB: {error}");
            None
        }
    }
}

fn overlay_options(area: Screen) -> WindowOptions {
    let logical = |value: i32| px(value as f32 / area.scale);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(logical(area.x), logical(area.y)),
            size(logical(area.width), logical(area.height)),
        ))),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("WinControlled".into()),
        window_min_size: Some(size(px(1.), px(1.))),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_is_enter_only_when_pressed_alone() {
        let pad = |held: &[PadButton]| PadState {
            held: held.to_vec(),
            ..PadState::default()
        };
        let (start, select) = (PadButton::Start, PadButton::Select);
        let run = |steps: &[&[PadButton]]| {
            let (mut armed, mut before, mut enters) = (false, pad(&[]), 0);
            for &held in steps {
                let now = pad(held);
                let (next, enter) = start_press(armed, &before, &now);
                (armed, before) = (next, now);
                enters += usize::from(enter);
            }
            enters
        };
        assert_eq!(run(&[&[start], &[]]), 1);
        assert_eq!(run(&[&[start], &[start, select], &[start], &[]]), 0);
        assert_eq!(run(&[&[select], &[select, start], &[select], &[]]), 0);
    }

    #[test]
    fn the_focus_only_returns_with_the_buttons_released() {
        assert_eq!(focus_step(false, true, false), Focus::Take);
        assert_eq!(focus_step(true, false, false), Focus::Wait);
        assert_eq!(focus_step(true, false, true), Focus::Return);
        assert_eq!(focus_step(true, true, true), Focus::Keep);
        assert_eq!(focus_step(false, false, true), Focus::Keep);
    }

    #[test]
    fn only_tv_and_settings_have_a_suboption() {
        let found: Vec<_> = (0..OPTIONS).filter_map(suboption).collect();
        assert_eq!(found, [Suboption::TvPreferences, Suboption::Shortcuts]);
    }

    #[test]
    fn the_shoulders_enter_and_walk_the_top_actions() {
        assert_eq!(shoulder(None, true), 0);
        assert_eq!(shoulder(None, false), OPTIONS - 1);
        assert_eq!(shoulder(Some(OPTIONS - 1), true), 0);
        assert_eq!(shoulder(Some(0), false), OPTIONS - 1);
    }

    #[test]
    fn a_trigger_clicks_unless_it_is_part_of_a_shortcut() {
        let pad = |held: &[PadButton]| PadState {
            held: held.to_vec(),
            ..PadState::default()
        };
        let (rt, guide) = (PadButton::RT, PadButton::Guide);
        assert!(clicking(false, true, &pad(&[rt]), rt));
        assert!(!clicking(false, true, &pad(&[guide, rt]), rt));
        // Já arrastando, o Guide não solta; esconder o cursor solta.
        assert!(clicking(true, true, &pad(&[guide, rt]), rt));
        assert!(!clicking(true, false, &pad(&[rt]), rt));
        assert!(!clicking(true, true, &pad(&[]), rt));
    }
}
