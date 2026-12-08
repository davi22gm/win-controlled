//! O teclado virtual: as teclas, a seleção e o que cada uma digita.

/// O que uma tecla faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Digita o caractere; o segundo vale em maiúsculas.
    Char(char, char),
    /// Uma tecla virtual do Windows, com o rótulo.
    Code(u16, &'static str),
    Shift,
    /// Ctrl, Alt e Win ficam presos até a próxima tecla.
    Modifier(u16, &'static str),
    Space,
    Close,
}

/// Uma tecla e a largura dela, em teclas comuns.
pub type Cap = (Key, f32);

const fn c(low: char, high: char) -> Cap {
    (Key::Char(low, high), 1.)
}

const fn code(key: u16, label: &'static str, width: f32) -> Cap {
    (Key::Code(key, label), width)
}

pub const ROWS: &[&[Cap]] = &[
    &[
        code(0x1b, "Esc", 1.5),
        code(0x70, "F1", 1.),
        code(0x71, "F2", 1.),
        code(0x72, "F3", 1.),
        code(0x73, "F4", 1.),
        code(0x74, "F5", 1.),
        code(0x75, "F6", 1.),
        code(0x76, "F7", 1.),
        code(0x77, "F8", 1.),
        code(0x78, "F9", 1.),
        code(0x79, "F10", 1.),
        code(0x7a, "F11", 1.),
        code(0x7b, "F12", 1.),
        code(0x2e, "Del", 1.5),
    ],
    &[
        c('\'', '"'),
        c('1', '!'),
        c('2', '@'),
        c('3', '#'),
        c('4', '$'),
        c('5', '%'),
        c('6', '¨'),
        c('7', '&'),
        c('8', '*'),
        c('9', '('),
        c('0', ')'),
        c('-', '_'),
        c('=', '+'),
        code(0x08, "⌫", 2.),
    ],
    &[
        code(0x09, "Tab", 1.5),
        c('q', 'Q'),
        c('w', 'W'),
        c('e', 'E'),
        c('r', 'R'),
        c('t', 'T'),
        c('y', 'Y'),
        c('u', 'U'),
        c('i', 'I'),
        c('o', 'O'),
        c('p', 'P'),
        c('[', '{'),
        c(']', '}'),
        (Key::Char('\\', '|'), 1.5),
    ],
    &[
        (Key::Shift, 2.),
        c('a', 'A'),
        c('s', 'S'),
        c('d', 'D'),
        c('f', 'F'),
        c('g', 'G'),
        c('h', 'H'),
        c('j', 'J'),
        c('k', 'K'),
        c('l', 'L'),
        c('ç', 'Ç'),
        c(';', ':'),
        code(0x0d, "Enter", 2.),
    ],
    &[
        c('z', 'Z'),
        c('x', 'X'),
        c('c', 'C'),
        c('v', 'V'),
        c('b', 'B'),
        c('n', 'N'),
        c('m', 'M'),
        c(',', '<'),
        c('.', '>'),
        c('/', '?'),
        code(0x24, "Home", 1.5),
        code(0x26, "↑", 1.),
        code(0x23, "End", 1.5),
        code(0x21, "PgUp", 1.),
    ],
    &[
        c('á', 'Á'),
        c('à', 'À'),
        c('â', 'Â'),
        c('ã', 'Ã'),
        c('é', 'É'),
        c('ê', 'Ê'),
        c('í', 'Í'),
        c('ó', 'Ó'),
        c('ô', 'Ô'),
        c('õ', 'Õ'),
        c('ú', 'Ú'),
        c('~', '^'),
        c('´', '`'),
        code(0x22, "PgDn", 2.),
    ],
    &[
        (Key::Modifier(0x11, "Ctrl"), 1.5),
        (Key::Modifier(0x5b, "Win"), 1.5),
        (Key::Modifier(0x12, "Alt"), 1.5),
        (Key::Space, 5.5),
        code(0x25, "←", 1.),
        code(0x28, "↓", 1.),
        code(0x27, "→", 1.),
        (Key::Close, 3.),
    ],
];

/// O que fazer no programa de baixo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    Char(char),
    Tap { key: u16, modifiers: Vec<u16> },
    Close,
    Nothing,
}

/// Quantos caracteres a prévia guarda.
const PREVIEW: usize = 200;

/// O que foi digitado por este teclado, para o usuário ver mesmo com o campo
/// escondido atrás dele. Não é a leitura do campo: o que já estava lá, ou foi
/// editado por outro meio, não aparece. Só fica na memória.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Preview {
    text: Vec<char>,
    caret: usize,
}

impl Preview {
    pub fn before(&self) -> String {
        self.text[..self.caret].iter().collect()
    }

    pub fn after(&self) -> String {
        self.text[self.caret..].iter().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    fn insert(&mut self, letter: char) {
        self.text.insert(self.caret, letter);
        self.caret += 1;
        if self.text.len() > PREVIEW {
            self.text.remove(0);
            self.caret = self.caret.saturating_sub(1);
        }
    }

    pub fn apply(&mut self, output: &Output) {
        match output {
            Output::Char(letter) => self.insert(*letter),
            // Um atalho como Ctrl+A muda o campo de um jeito que não se sabe.
            Output::Tap { modifiers, .. } if !modifiers.is_empty() => *self = Self::default(),
            Output::Tap { key, .. } => match key {
                0x20 => self.insert(' '),
                0x08 if self.caret > 0 => {
                    self.caret -= 1;
                    self.text.remove(self.caret);
                }
                0x2e if self.caret < self.text.len() => {
                    self.text.remove(self.caret);
                }
                0x25 => self.caret = self.caret.saturating_sub(1),
                0x27 => self.caret = (self.caret + 1).min(self.text.len()),
                0x24 => self.caret = 0,
                0x23 => self.caret = self.text.len(),
                // Enviar, trocar de campo ou sair começa outro texto.
                0x0d | 0x09 | 0x1b | 0x26 | 0x28 | 0x21 | 0x22 | 0x5b => *self = Self::default(),
                _ => {}
            },
            Output::Close | Output::Nothing => {}
        }
    }
}

/// A tecla virtual de um caractere, quando é a mesma em qualquer teclado.
fn code_of(letter: char) -> Option<u16> {
    match letter.to_ascii_uppercase() {
        key @ ('A'..='Z' | '0'..='9') => Some(key as u16),
        '=' => Some(0xbb),
        ',' => Some(0xbc),
        '-' => Some(0xbd),
        '.' => Some(0xbe),
        _ => None,
    }
}

/// A linha e a coluna da tecla que casa com `wanted`.
pub fn position(wanted: impl Fn(Key) -> bool) -> Option<(usize, usize)> {
    ROWS.iter().enumerate().find_map(|(row, caps)| {
        let column = caps.iter().position(|cap| wanted(cap.0))?;
        Some((row, column))
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keyboard {
    pub row: usize,
    pub column: usize,
    pub shift: bool,
    /// Os modificadores presos.
    pub modifiers: Vec<u16>,
    pub typed: Preview,
    /// Com LT apertado, os modificadores ficam presos até ele ser solto.
    combining: bool,
    /// As teclas do atalho em montagem, na ordem em que foram apertadas.
    pub picked: Vec<Key>,
}

/// A posição do meio de uma tecla na linha.
fn center(row: usize, column: usize) -> f32 {
    let before: f32 = ROWS[row][..column].iter().map(|cap| cap.1).sum();
    before + ROWS[row][column].1 / 2.
}

/// A tecla de `row` mais perto da posição `x`.
fn nearest(row: usize, x: f32) -> usize {
    (0..ROWS[row].len())
        .min_by(|&a, &b| {
            (center(row, a) - x)
                .abs()
                .total_cmp(&(center(row, b) - x).abs())
        })
        .unwrap_or(0)
}

impl Keyboard {
    pub fn new() -> Self {
        // Começa no meio, na letra "g".
        Self {
            row: 3,
            column: 5,
            ..Self::default()
        }
    }

    /// Anda de lado, dando a volta na linha.
    pub fn sideways(&mut self, step: isize) {
        let length = ROWS[self.row].len() as isize;
        self.column = (self.column as isize + step).rem_euclid(length) as usize;
    }

    /// Anda para cima ou para baixo. Falso se já estava na ponta.
    pub fn vertical(&mut self, down: bool) -> bool {
        let row = if down {
            self.row + 1
        } else {
            match self.row.checked_sub(1) {
                Some(row) => row,
                None => return false,
            }
        };
        if row >= ROWS.len() {
            return false;
        }
        self.column = nearest(row, center(self.row, self.column));
        self.row = row;
        true
    }

    pub fn combine(&mut self, on: bool) {
        if self.combining && !on {
            self.modifiers.clear();
            self.picked.clear();
        }
        self.combining = on;
    }

    /// Os modificadores da tecla que vai ser enviada.
    fn used_modifiers(&mut self) -> Vec<u16> {
        if self.combining {
            self.modifiers.clone()
        } else {
            self.picked.clear();
            std::mem::take(&mut self.modifiers)
        }
    }

    fn toggle(&mut self, modifier: u16) -> bool {
        let held = self.modifiers.contains(&modifier);
        if held {
            self.modifiers.retain(|&other| other != modifier);
        } else {
            self.modifiers.push(modifier);
        }
        !held
    }

    /// Aperta a tecla selecionada.
    pub fn press(&mut self) -> Output {
        self.activate(ROWS[self.row][self.column].0)
    }

    pub fn activate(&mut self, key: Key) -> Output {
        let output = self.act(key);
        // Segurando LT, as teclas enviadas também entram na ordem.
        if self.combining && matches!(output, Output::Tap { .. }) && !self.picked.contains(&key) {
            self.picked.push(key);
        }
        output
    }

    /// Marca ou desmarca um modificador na ordem do atalho.
    fn pick(&mut self, key: Key, held: bool) {
        self.picked.retain(|&other| other != key);
        if held {
            self.picked.push(key);
        }
    }

    fn act(&mut self, key: Key) -> Output {
        match key {
            Key::Char(low, high) => {
                let shifted = self.shift || self.modifiers.contains(&0x10);
                let letter = if shifted { high } else { low };
                // Só com Shift, é apenas o caractere em maiúscula.
                if self.modifiers.iter().all(|&held| held == 0x10) {
                    if !self.combining {
                        self.modifiers.clear();
                    }
                    return Output::Char(letter);
                }
                // Um atalho como Ctrl+C precisa da tecla, não do caractere.
                match code_of(low) {
                    Some(key) => Output::Tap {
                        key,
                        modifiers: self.used_modifiers(),
                    },
                    None => Output::Char(letter),
                }
            }
            Key::Code(key, _) => Output::Tap {
                key,
                modifiers: self.used_modifiers(),
            },
            Key::Space => Output::Tap {
                key: 0x20,
                modifiers: self.used_modifiers(),
            },
            Key::Shift => {
                // Combinando, o Shift faz parte do atalho (Ctrl+Shift+Esc).
                if self.combining {
                    let held = self.toggle(0x10);
                    self.pick(key, held);
                } else {
                    self.shift = !self.shift;
                }
                Output::Nothing
            }
            Key::Modifier(code, _) => {
                let held = self.toggle(code);
                self.pick(key, held);
                // Apertar de novo o Win preso abre o menu Iniciar.
                if !held && code == 0x5b {
                    return Output::Tap {
                        key: code,
                        modifiers: Vec::new(),
                    };
                }
                Output::Nothing
            }
            Key::Close => Output::Close,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_have_the_same_width() {
        for row in ROWS {
            let width: f32 = row.iter().map(|cap| cap.1).sum();
            assert!((width - 15.).abs() < 1.01, "{width}");
        }
    }

    #[test]
    fn moving_keeps_the_column_by_position_and_wraps() {
        let mut keyboard = Keyboard::new();
        assert_eq!(keyboard.press(), Output::Char('g'));
        assert!(keyboard.vertical(false));
        assert_eq!(keyboard.press(), Output::Char('t'));
        keyboard.column = 0;
        keyboard.sideways(-1);
        assert_eq!(keyboard.column, ROWS[keyboard.row].len() - 1);
        keyboard.row = 0;
        assert!(!keyboard.vertical(false));
    }

    #[test]
    fn the_preview_follows_typing_erasing_and_the_caret() {
        let tap = |key| Output::Tap {
            key,
            modifiers: Vec::new(),
        };
        let mut preview = Preview::default();
        for output in [
            Output::Char('o'),
            Output::Char('i'),
            tap(0x20),
            tap(0x08),
            tap(0x25),
            Output::Char('x'),
        ] {
            preview.apply(&output);
        }
        assert_eq!(
            (preview.before(), preview.after()),
            ("ox".into(), "i".into())
        );
        preview.apply(&tap(0x0d));
        assert!(preview.is_empty());
        assert_eq!(position(|key| key == Key::Shift), Some((3, 0)));
    }

    #[test]
    fn holding_to_combine_keeps_the_modifiers_until_released() {
        let mut keyboard = Keyboard::new();
        let ctrl = |key: u8, modifiers: &[u16]| Output::Tap {
            key: key.into(),
            modifiers: modifiers.to_vec(),
        };
        keyboard.combine(true);
        keyboard.activate(Key::Modifier(0x11, "Ctrl"));
        assert_eq!(keyboard.activate(Key::Char('c', 'C')), ctrl(b'C', &[0x11]));
        keyboard.activate(Key::Shift);
        assert_eq!(
            keyboard.activate(Key::Char('v', 'V')),
            ctrl(b'V', &[0x11, 0x10])
        );
        assert_eq!(
            keyboard.picked,
            [
                Key::Modifier(0x11, "Ctrl"),
                Key::Char('c', 'C'),
                Key::Shift,
                Key::Char('v', 'V')
            ]
        );
        keyboard.combine(false);
        assert!(keyboard.modifiers.is_empty() && !keyboard.shift && keyboard.picked.is_empty());
        assert_eq!(keyboard.activate(Key::Char('c', 'C')), Output::Char('c'));
    }

    #[test]
    fn shift_stays_and_modifiers_last_one_key() {
        let mut keyboard = Keyboard::new();
        keyboard.activate(Key::Shift);
        assert_eq!(keyboard.press(), Output::Char('G'));
        keyboard.activate(Key::Modifier(0x11, "Ctrl"));
        assert_eq!(
            keyboard.activate(Key::Char('c', 'C')),
            Output::Tap {
                key: u16::from(b'C'),
                modifiers: vec![0x11]
            }
        );
        assert_eq!(keyboard.press(), Output::Char('G'));
    }
}
