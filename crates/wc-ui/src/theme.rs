//! Tokens visuais dos temas claro e escuro.
//!
//! Componentes nunca usam cores literais: tudo vem de [`Palette`].

use gpui::{Hsla, WindowAppearance, rgb};
use wc_core::ThemePreference;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

impl ThemeMode {
    /// Combina a escolha do usuário com a aparência atual do sistema.
    pub fn resolve(preference: ThemePreference, system: WindowAppearance) -> Self {
        match preference {
            ThemePreference::Light => Self::Light,
            ThemePreference::Dark => Self::Dark,
            ThemePreference::System => match system {
                WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Light,
                WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
            },
        }
    }

    pub fn palette(self) -> Palette {
        match self {
            Self::Light => Palette::light(),
            Self::Dark => Palette::dark(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    /// Fundo da janela: barra de título e barra lateral.
    pub background: Hsla,
    /// Painel principal de conteúdo.
    pub surface: Hsla,
    /// Cartões e menus sobre o painel.
    pub raised: Hsla,
    pub border: Hsla,
    /// Realce ao passar o ponteiro.
    pub hover: Hsla,
    /// Item selecionado.
    pub selected: Hsla,
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    /// Conteúdo sobre a cor de destaque.
    pub on_accent: Hsla,
    pub danger: Hsla,
    pub on_danger: Hsla,
    /// Sinal de atividade.
    pub success: Hsla,
    /// Texto de aviso.
    pub warning: Hsla,
}

impl Palette {
    fn dark() -> Self {
        Self {
            background: color(0x0a0a0c),
            surface: color(0x111113),
            raised: color(0x18181b),
            border: color(0x232327),
            hover: color(0x1b1b1f),
            selected: color(0x212126),
            text: color(0xf4f4f5),
            text_secondary: color(0xb4b4bd),
            text_muted: color(0x80808a),
            accent: color(0x8aadf4),
            on_accent: color(0x10131a),
            danger: color(0xc42b1c),
            on_danger: color(0xffffff),
            success: color(0x3fcf6e),
            warning: color(0xf5b94a),
        }
    }

    fn light() -> Self {
        Self {
            background: color(0xececef),
            surface: color(0xf8f8f9),
            raised: color(0xffffff),
            border: color(0xdedee3),
            hover: color(0xe2e2e7),
            selected: color(0xdadae1),
            text: color(0x18181b),
            text_secondary: color(0x45454e),
            text_muted: color(0x65656f),
            accent: color(0x2f5fd0),
            on_accent: color(0xffffff),
            danger: color(0xc42b1c),
            on_danger: color(0xffffff),
            success: color(0x1a9d4b),
            warning: color(0x9a6100),
        }
    }
}

fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_preference_overrides_the_system() {
        let system = WindowAppearance::Dark;
        assert_eq!(
            ThemeMode::resolve(ThemePreference::Light, system),
            ThemeMode::Light
        );
    }

    #[test]
    fn system_preference_follows_the_window_appearance() {
        for (appearance, expected) in [
            (WindowAppearance::Light, ThemeMode::Light),
            (WindowAppearance::VibrantLight, ThemeMode::Light),
            (WindowAppearance::Dark, ThemeMode::Dark),
            (WindowAppearance::VibrantDark, ThemeMode::Dark),
        ] {
            assert_eq!(
                ThemeMode::resolve(ThemePreference::System, appearance),
                expected
            );
        }
    }
}
