//! O que um controle está fazendo agora.

use std::io;

const STICK_SLACK: f32 = 0.25;
const TRIGGER_SLACK: f32 = 0.1;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stick {
    /// De -1 (esquerda) a 1 (direita).
    pub x: f32,
    /// De -1 (baixo) a 1 (cima).
    pub y: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Input {
    /// Os botões seguem o desenho do controle de Xbox, e podem ser chamados
    /// pelos nomes dele; do contrário, só pelo número.
    pub xbox: bool,
    pub buttons: Vec<bool>,
    /// Cima, direita, baixo e esquerda; `None` se não há direcional.
    pub dpad: Option<[bool; 4]>,
    pub sticks: Vec<Stick>,
    /// De 0 (solto) a 1 (no fundo).
    pub triggers: Vec<f32>,
    /// Eixos sem papel conhecido, de -1 a 1.
    pub axes: Vec<f32>,
}

impl Input {
    /// Quantos eixos o controle tem, contando analógicos e gatilhos.
    pub fn axis_count(&self) -> usize {
        self.sticks.len() * 2 + self.triggers.len() + self.axes.len()
    }

    /// Se alguém está mexendo no controle. As folgas ignoram um analógico ou
    /// gatilho que não volta exatamente ao zero. Os eixos sem papel conhecido não
    /// têm um zero certo, e são comparados com os de `rest`, a primeira leitura.
    pub fn is_active(&self, rest: &Self) -> bool {
        self.buttons.contains(&true)
            || self.dpad.is_some_and(|dpad| dpad.contains(&true))
            || self
                .sticks
                .iter()
                .any(|stick| stick.x.abs() > STICK_SLACK || stick.y.abs() > STICK_SLACK)
            || self.triggers.iter().any(|&value| value > TRIGGER_SLACK)
            || self
                .axes
                .iter()
                .zip(&rest.axes)
                .any(|(now, rest)| (now - rest).abs() > STICK_SLACK)
    }
}

/// Um controle aberto para leitura. `read` não bloqueia.
pub trait LiveInput: Send {
    fn read(&mut self) -> io::Result<Input>;
}

/// A posição de `value` entre `min` e `max`, de 0 a 1.
pub fn fraction(value: i64, min: i64, max: i64) -> f32 {
    if max <= min {
        return 0.;
    }
    ((value - min) as f32 / (max - min) as f32).clamp(0., 1.)
}

/// Um direcional HID: oito posições em sentido horário a partir de cima; fora
/// disso, solto.
pub fn hat(value: i64, min: i64) -> [bool; 4] {
    match value - min {
        position @ 0..8 => [
            matches!(position, 7 | 0 | 1),
            matches!(position, 1..=3),
            matches!(position, 3..=5),
            matches!(position, 5..=7),
        ],
        _ => [false; 4],
    }
}

/// O nome do fabricante pelo código USB, para os mais comuns em controles.
pub const fn vendor_name(vendor: u16) -> Option<&'static str> {
    Some(match vendor {
        0x2dc8 => "8BitDo",
        0x045e => "Microsoft",
        0x054c => "Sony",
        0x057e => "Nintendo",
        0x046d => "Logitech",
        0x1532 => "Razer",
        0x0f0d => "HORI",
        0x20d6 => "PowerA",
        0x0e6f => "PDP",
        0x28de => "Valve",
        0x3537 => "GameSir",
        0x044f => "Thrustmaster",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drift_is_not_activity() {
        let rest = Input {
            axes: vec![-1.],
            ..Input::default()
        };
        let drifting = Input {
            sticks: vec![Stick { x: 0.1, y: -0.1 }],
            triggers: vec![0.05],
            ..rest.clone()
        };
        assert!(!drifting.is_active(&rest));
        for moved in [
            Input {
                buttons: vec![true],
                ..rest.clone()
            },
            Input {
                triggers: vec![0.5],
                ..rest.clone()
            },
            Input {
                axes: vec![0.],
                ..rest.clone()
            },
        ] {
            assert!(moved.is_active(&rest), "{moved:?}");
        }
    }

    #[test]
    fn values_become_fractions_of_their_range() {
        assert_eq!(fraction(0, 0, 255), 0.);
        assert_eq!(fraction(255, 0, 255), 1.);
        assert_eq!(fraction(0, -10, 10), 0.5);
        assert_eq!(fraction(900, 0, 255), 1.);
        assert_eq!(fraction(5, 0, 0), 0.);
    }

    #[test]
    fn a_hat_covers_the_diagonals_and_rests_out_of_range() {
        assert_eq!(hat(1, 1), [true, false, false, false]);
        assert_eq!(hat(2, 1), [true, true, false, false]);
        assert_eq!(hat(8, 1), [true, false, false, true]);
        assert_eq!(hat(0, 1), [false; 4]);
        assert_eq!(hat(15, 0), [false; 4]);
    }
}
