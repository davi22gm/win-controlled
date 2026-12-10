//! O HUB: os atalhos que o abrem, como um conjunto de teclas é reconhecido e o
//! que o app pede ao sistema para ele funcionar.

use std::io;

use serde::{Deserialize, Serialize};

use crate::{
    WindowId,
    input::{Input, Stick},
};

/// Um botão de controle, pelos nomes do controle de Xbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PadButton {
    Guide,
    Select,
    Start,
    LB,
    RB,
    LT,
    RT,
    LS,
    RS,
    A,
    B,
    X,
    Y,
    Up,
    Down,
    Left,
    Right,
}

impl PadButton {
    pub const ALL: [Self; 17] = [
        Self::Guide,
        Self::Select,
        Self::Start,
        Self::LB,
        Self::RB,
        Self::LT,
        Self::RT,
        Self::LS,
        Self::RS,
        Self::A,
        Self::B,
        Self::X,
        Self::Y,
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Guide => "Guide",
            Self::Select => "Select",
            Self::Start => "Start",
            Self::LB => "LB",
            Self::RB => "RB",
            Self::LT => "LT",
            Self::RT => "RT",
            Self::LS => "LS",
            Self::RS => "RS",
            Self::A => "A",
            Self::B => "B",
            Self::X => "X",
            Self::Y => "Y",
            Self::Up => "↑",
            Self::Down => "↓",
            Self::Left => "←",
            Self::Right => "→",
        }
    }
}

/// O que os controles estão fazendo, já somados.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PadState {
    pub held: Vec<PadButton>,
    pub left: Stick,
    pub right: Stick,
}

/// Meio curso: acima disso um gatilho conta como apertado.
const TRIGGER_PRESSED: f32 = 0.5;

impl PadState {
    pub fn holds(&self, button: PadButton) -> bool {
        self.held.contains(&button)
    }

    fn hold(&mut self, button: PadButton, on: bool) {
        if on && !self.holds(button) {
            self.held.push(button);
        }
    }

    /// Junta a leitura de um controle. `sony` troca a ordem dos botões; de um
    /// genérico desconhecido só valem direcional, gatilhos e analógicos.
    pub fn add(&mut self, input: &Input, sony: bool) {
        use PadButton::{
            A, B, Down, Guide, LB, LS, LT, Left, RB, RS, RT, Right, Select, Start, Up, X, Y,
        };
        let order: &[(usize, PadButton)] = if input.xbox {
            &[
                (0, A),
                (1, B),
                (2, X),
                (3, Y),
                (4, LB),
                (5, RB),
                (6, Select),
                (7, Start),
                (8, LS),
                (9, RS),
                (10, Guide),
            ]
        } else if sony {
            &[
                (0, X),
                (1, A),
                (2, B),
                (3, Y),
                (4, LB),
                (5, RB),
                (8, Select),
                (9, Start),
                (10, LS),
                (11, RS),
                (12, Guide),
            ]
        } else {
            &[]
        };
        for &(index, button) in order {
            self.hold(button, input.buttons.get(index) == Some(&true));
        }
        if let Some(dpad) = input.dpad {
            for (on, button) in dpad.into_iter().zip([Up, Right, Down, Left]) {
                self.hold(button, on);
            }
        }
        for (&value, button) in input.triggers.iter().zip([LT, RT]) {
            self.hold(button, value > TRIGGER_PRESSED);
        }
        // De vários controles, vale o analógico mais afastado do centro.
        let farther = |current: Stick, other: Option<&Stick>| match other {
            Some(&other) if other.x.hypot(other.y) > current.x.hypot(current.y) => other,
            _ => current,
        };
        self.left = farther(self.left, input.sticks.first());
        self.right = farther(self.right, input.sticks.get(1));
    }
}

/// Um conjunto de teclas do teclado ou de botões. Vazio é um atalho sem tecla.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Binding {
    /// Códigos de tecla virtual do Windows.
    pub keys: Vec<u16>,
    pub pad: Vec<PadButton>,
}

impl Binding {
    pub fn pad(buttons: &[PadButton]) -> Self {
        Self {
            keys: Vec::new(),
            pad: buttons.to_vec(),
        }
    }

    /// Sem o `Guide` que acompanha `Select + Start`: com a janela do app em foco
    /// ele aparece junto, sem ter sido apertado, e fora dele não. Os três juntos
    /// valem o mesmo que os dois.
    #[must_use]
    pub fn normalized(&self) -> Self {
        let mut binding = self.clone();
        if binding.pad.contains(&PadButton::Select) && binding.pad.contains(&PadButton::Start) {
            binding.pad.retain(|&button| button != PadButton::Guide);
        }
        binding
    }

    /// A, B, X, Y ou uma direção sozinhos: são usados para navegar, e como atalho
    /// disparariam a toda hora.
    pub fn is_navigation_alone(&self) -> bool {
        use PadButton::{A, B, Down, Left, Right, Up, X, Y};
        self.keys.is_empty()
            && matches!(
                self.pad.as_slice(),
                [A | B | X | Y | Up | Down | Left | Right]
            )
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.pad.is_empty()
    }

    /// "Guide + LT", "Ctrl + K".
    pub fn label(&self) -> String {
        let shown = self.normalized();
        let keys = shown.keys.iter().map(|&key| key_name(key));
        let pad = shown.pad.iter().map(|button| button.name().to_string());
        keys.chain(pad).collect::<Vec<_>>().join(" + ")
    }

    /// O mesmo conjunto, em qualquer ordem.
    fn same(&self, other: &Self) -> bool {
        fn equal<T: PartialEq>(a: &[T], b: &[T]) -> bool {
            a.len() == b.len() && a.iter().all(|item| b.contains(item))
        }
        let (own, other) = (self.normalized(), other.normalized());
        !own.is_empty() && equal(&own.keys, &other.keys) && equal(&own.pad, &other.pad)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubAction {
    Hub,
    Keyboard,
    Cursor,
    Grid,
    Mixer,
    VolumeUp,
    VolumeDown,
    AppVolumeUp,
    AppVolumeDown,
    CloseApp,
    SwitchApp,
}

impl HubAction {
    pub const ALL: [Self; 11] = [
        Self::Hub,
        Self::Keyboard,
        Self::Cursor,
        Self::Grid,
        Self::Mixer,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::AppVolumeUp,
        Self::AppVolumeDown,
        Self::CloseApp,
        Self::SwitchApp,
    ];
}

/// A tecla primária e a secundária de uma ação.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Slots {
    pub primary: Binding,
    pub secondary: Binding,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcuts {
    pub hub: Slots,
    pub keyboard: Slots,
    pub cursor: Slots,
    pub grid: Slots,
    pub mixer: Slots,
    pub volume_up: Slots,
    pub volume_down: Slots,
    pub app_volume_up: Slots,
    pub app_volume_down: Slots,
    pub close_app: Slots,
    pub switch_app: Slots,
}

impl Default for Shortcuts {
    fn default() -> Self {
        let only = |buttons: &[PadButton]| Slots {
            primary: Binding::pad(buttons),
            secondary: Binding::default(),
        };
        Self {
            hub: only(&[PadButton::Guide]),
            keyboard: only(&[PadButton::Guide, PadButton::LT]),
            cursor: only(&[PadButton::Guide, PadButton::RT]),
            // As demais começam sem tecla.
            grid: Slots::default(),
            mixer: Slots::default(),
            volume_up: Slots::default(),
            volume_down: Slots::default(),
            app_volume_up: Slots::default(),
            app_volume_down: Slots::default(),
            close_app: Slots::default(),
            switch_app: Slots::default(),
        }
    }
}

impl Shortcuts {
    pub fn slots(&self, action: HubAction) -> &Slots {
        match action {
            HubAction::Hub => &self.hub,
            HubAction::Keyboard => &self.keyboard,
            HubAction::Cursor => &self.cursor,
            HubAction::Grid => &self.grid,
            HubAction::Mixer => &self.mixer,
            HubAction::VolumeUp => &self.volume_up,
            HubAction::VolumeDown => &self.volume_down,
            HubAction::AppVolumeUp => &self.app_volume_up,
            HubAction::AppVolumeDown => &self.app_volume_down,
            HubAction::CloseApp => &self.close_app,
            HubAction::SwitchApp => &self.switch_app,
        }
    }

    fn slots_mut(&mut self, action: HubAction) -> &mut Slots {
        match action {
            HubAction::Hub => &mut self.hub,
            HubAction::Keyboard => &mut self.keyboard,
            HubAction::Cursor => &mut self.cursor,
            HubAction::Grid => &mut self.grid,
            HubAction::Mixer => &mut self.mixer,
            HubAction::VolumeUp => &mut self.volume_up,
            HubAction::VolumeDown => &mut self.volume_down,
            HubAction::AppVolumeUp => &mut self.app_volume_up,
            HubAction::AppVolumeDown => &mut self.app_volume_down,
            HubAction::CloseApp => &mut self.close_app,
            HubAction::SwitchApp => &mut self.switch_app,
        }
    }

    /// Define uma tecla. Ela sai de onde já estava: um conjunto faz uma coisa só.
    pub fn set(&mut self, action: HubAction, secondary: bool, binding: Binding) {
        let binding = binding.normalized();
        for other in HubAction::ALL {
            let slots = self.slots_mut(other);
            for slot in [&mut slots.primary, &mut slots.secondary] {
                if slot.same(&binding) {
                    *slot = Binding::default();
                }
            }
        }
        let slots = self.slots_mut(action);
        if secondary {
            slots.secondary = binding;
        } else {
            slots.primary = binding;
        }
    }

    /// A ação do conjunto que acabou de ser solto.
    pub fn action(&self, pressed: &Binding) -> Option<HubAction> {
        HubAction::ALL.into_iter().find(|&action| {
            let slots = self.slots(action);
            slots.primary.same(pressed) || slots.secondary.same(pressed)
        })
    }
}

/// Reconhece um conjunto quando a primeira tecla dele é solta, com tudo que
/// chegou a estar apertado. Assim `Guide` não dispara no caminho de `Guide + LT`.
#[derive(Debug, Clone)]
pub struct Chord<T> {
    held: Vec<T>,
    peak: Vec<T>,
    /// Já entregue; espera tudo ser solto.
    spent: bool,
}

impl<T> Default for Chord<T> {
    fn default() -> Self {
        Self {
            held: Vec::new(),
            peak: Vec::new(),
            spent: false,
        }
    }
}

impl<T: PartialEq + Copy> Chord<T> {
    /// O que está apertado agora.
    pub fn held(&self) -> &[T] {
        &self.held
    }

    /// O conjunto atual já agiu: soltar não faz mais nada.
    pub fn consume(&mut self) {
        self.spent = true;
    }

    pub fn press(&mut self, item: T) {
        if !self.held.contains(&item) {
            self.held.push(item);
            self.peak.push(item);
        }
    }

    pub fn release(&mut self, item: T) -> Option<Vec<T>> {
        let before = self.held.len();
        self.held.retain(|&held| held != item);
        if self.held.len() == before {
            return None;
        }
        let done = (!self.spent).then(|| self.peak.clone());
        self.spent = true;
        if self.held.is_empty() {
            *self = Self::default();
        }
        done
    }

    /// Leva o estado a `now`, soltando e apertando o que mudou.
    pub fn update(&mut self, now: &[T]) -> Option<Vec<T>> {
        let released: Vec<T> = self
            .held
            .iter()
            .copied()
            .filter(|item| !now.contains(item))
            .collect();
        let mut done = None;
        for item in released {
            done = self.release(item).or(done);
        }
        for &item in now {
            self.press(item);
        }
        done
    }
}

/// O nome de uma tecla virtual.
pub fn key_name(key: u16) -> String {
    let fixed = match key {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0d => "Enter",
        0x10 => "Shift",
        0x11 => "Ctrl",
        0x12 => "Alt",
        0x13 => "Pause",
        0x14 => "Caps Lock",
        0x1b => "Esc",
        0x20 => "Space",
        0x21 => "Page Up",
        0x22 => "Page Down",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        0x2c => "Print Screen",
        0x2d => "Insert",
        0x2e => "Delete",
        0x5b => "Win",
        0x5d => "Menu",
        0x90 => "Num Lock",
        0x91 => "Scroll Lock",
        0xba => "Ç",
        0xbb => "=",
        0xbc => ",",
        0xbd => "-",
        0xbe => ".",
        0x30..=0x39 | 0x41..=0x5a => {
            return char::from(key as u8).to_string();
        }
        0x60..=0x69 => return format!("Num {}", key - 0x60),
        0x70..=0x87 => return format!("F{}", key - 0x6f),
        _ => return format!("#{key:02X}"),
    };
    fixed.to_string()
}

/// Esquerda e direita de um modificador contam como a mesma tecla.
pub fn plain_key(key: u16) -> u16 {
    match key {
        0xa0 | 0xa1 => 0x10,
        0xa2 | 0xa3 => 0x11,
        0xa4 | 0xa5 => 0x12,
        0x5c => 0x5b,
        other => other,
    }
}

/// O que chega do sistema ao HUB.
#[derive(Debug, Clone, PartialEq)]
pub enum HubInput {
    Pad(PadState),
    /// Uma tecla do teclado físico.
    Key {
        key: u16,
        down: bool,
    },
}

/// Um monitor, em pixels físicos, e a escala dele.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f32,
}

/// O que o HUB pede ao sistema. Chamado na thread da interface, sem bloquear.
pub trait HubSystem {
    /// Se o Windows abre a Xbox Game Bar pelo botão do controle.
    fn game_bar_on_controller(&self) -> bool;
    /// Liga ou desliga essa opção do Windows.
    fn set_game_bar_button(&self, on: bool) -> io::Result<()>;
    /// Quanto precisa ser lido. Com `everything` (HUB, cursor ou gravação de
    /// atalho), tudo; sem ele, só as teclas `keys` e os botões, para pesar o
    /// mínimo enquanto o usuário joga.
    fn listen(&self, everything: bool, keys: &[u16]);
    /// Impede que as teclas do teclado físico cheguem aos programas.
    fn block_keyboard(&self, block: bool);
    /// Digita um caractere no programa em primeiro plano.
    fn type_char(&self, letter: char);
    /// Aperta e solta uma tecla, com os modificadores segurados.
    fn tap(&self, key: u16, modifiers: &[u16]);
    /// Aperta ou solta um botão do mouse, o esquerdo ou o direito.
    fn mouse_button(&self, right: bool, down: bool);
    /// Gira a roda do mouse; positivo para cima, 120 por dente.
    fn scroll(&self, delta: i32);
    /// O monitor do programa em primeiro plano.
    fn screen(&self) -> Screen;
    /// Põe a janela por cima de tudo, sem tomar o foco, cobrindo a área dada.
    /// Com `click_through`, o mouse passa por ela.
    fn overlay(&self, window: WindowId, area: Screen, click_through: bool);
    /// Dá o foco a uma janela sobreposta: a maioria dos jogos ignora o controle
    /// sem ele. O programa de antes continua contando como o que está em foco.
    fn take_focus(&self, window: WindowId);
    /// Devolve o foco ao programa de antes, se ele ainda estiver com a janela
    /// de [`Self::take_focus`].
    fn return_focus(&self);
    /// Uma vibração curta no controle `id` ou, sem ele, no último que teve um
    /// botão apertado. Os de `muted` não vibram.
    fn rumble(&self, id: Option<&str>, muted: &[String]);
    /// Liga ou desliga o cursor do controle, movido pelo analógico direito.
    fn controller_cursor(&self, visible: bool);
}

#[cfg(test)]
mod tests {
    use super::*;
    use PadButton::{Guide, LT, RT};

    #[test]
    fn a_longer_chord_does_not_fire_the_shorter_one() {
        let mut consumed = Chord::default();
        consumed.press(Guide);
        consumed.consume();
        assert_eq!(consumed.release(Guide), None);

        let shortcuts = Shortcuts::default();
        let mut chord = Chord::default();
        let mut fired = Vec::new();
        for now in [
            vec![Guide],
            vec![Guide, LT],
            vec![LT],
            vec![],
            vec![Guide],
            vec![],
        ] {
            if let Some(buttons) = chord.update(&now) {
                fired.extend(shortcuts.action(&Binding::pad(&buttons)));
            }
        }
        assert_eq!(fired, [HubAction::Keyboard, HubAction::Hub]);
    }

    #[test]
    fn the_extra_guide_of_select_and_start_does_not_matter() {
        use PadButton::{Select, Start};
        let mut shortcuts = Shortcuts::default();
        // Gravado com a janela em foco, com o Guide junto, como no arquivo antigo.
        shortcuts.hub.primary = Binding::pad(&[Select, Start, Guide]);
        for pressed in [vec![Select, Start], vec![Start, Guide, Select]] {
            assert_eq!(
                shortcuts.action(&Binding::pad(&pressed)),
                Some(HubAction::Hub)
            );
        }
        assert_eq!(shortcuts.hub.primary.label(), "Select + Start");
        assert_eq!(shortcuts.action(&Binding::pad(&[Guide])), None);
        shortcuts.set(HubAction::Cursor, false, Binding::pad(&[Guide, Select]));
        assert_eq!(shortcuts.cursor.primary.pad, [Guide, Select]);
    }

    #[test]
    fn the_new_actions_start_without_keys_and_keep_one_owner() {
        let mut shortcuts = Shortcuts::default();
        for action in &HubAction::ALL[3..] {
            let slots = shortcuts.slots(*action);
            assert!(slots.primary.is_empty() && slots.secondary.is_empty());
        }
        let up = Binding::pad(&[PadButton::Select, PadButton::Up]);
        shortcuts.set(HubAction::VolumeUp, false, up.clone());
        shortcuts.set(HubAction::SwitchApp, true, up.clone());
        assert!(shortcuts.volume_up.primary.is_empty());
        assert_eq!(shortcuts.action(&up), Some(HubAction::SwitchApp));
    }

    #[test]
    fn a_navigation_button_alone_is_not_a_shortcut() {
        assert!(Binding::pad(&[PadButton::A]).is_navigation_alone());
        assert!(Binding::pad(&[PadButton::Up]).is_navigation_alone());
        assert!(!Binding::pad(&[Guide]).is_navigation_alone());
        assert!(!Binding::pad(&[PadButton::Select, PadButton::A]).is_navigation_alone());
    }

    #[test]
    fn a_binding_belongs_to_one_action() {
        let mut shortcuts = Shortcuts::default();
        shortcuts.set(HubAction::Hub, true, Binding::pad(&[RT, Guide]));
        assert!(shortcuts.cursor.primary.is_empty());
        assert_eq!(
            shortcuts.action(&Binding::pad(&[Guide, RT])),
            Some(HubAction::Hub)
        );
        assert_eq!(shortcuts.action(&Binding::default()), None);
    }

    #[test]
    fn labels_and_modifiers() {
        let binding = Binding {
            keys: vec![plain_key(0xa2), 0x4b],
            pad: Vec::new(),
        };
        assert_eq!(binding.label(), "Ctrl + K");
        assert_eq!(Binding::pad(&[Guide, LT]).label(), "Guide + LT");
    }

    #[test]
    fn a_reading_becomes_buttons() {
        let mut state = PadState::default();
        let mut buttons = vec![false; 11];
        buttons[10] = true;
        state.add(
            &Input {
                xbox: true,
                buttons,
                triggers: vec![0.9, 0.2],
                dpad: Some([true, false, false, false]),
                ..Input::default()
            },
            false,
        );
        assert_eq!(state.held, [Guide, PadButton::Up, LT]);
    }
}
