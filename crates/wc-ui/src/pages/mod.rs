//! Páginas navegáveis pelo menu.
//!
//! Uma página com estado, como a de configurações, tem módulo próprio e é uma
//! `Entity`. Controles ainda tem só o cabeçalho; ganha um módulo
//! quando tiver conteúdo.

mod search;
mod settings;

use gpui::{AnyElement, Div, Entity, IntoElement as _, ParentElement as _, Styled as _, div, px};
use wc_core::PagePreference;

use crate::{assets::IconName, i18n::Strings, theme::Palette};

pub use settings::SettingsPage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Controls,
    Settings,
}

impl Page {
    pub const fn from_preference(preference: PagePreference) -> Self {
        match preference {
            PagePreference::Controls => Self::Controls,
            PagePreference::Settings => Self::Settings,
        }
    }

    pub const fn preference(self) -> PagePreference {
        match self {
            Self::Controls => PagePreference::Controls,
            Self::Settings => PagePreference::Settings,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Controls => "page-controls",
            Self::Settings => "page-settings",
        }
    }

    pub const fn icon(self) -> IconName {
        match self {
            Self::Controls => IconName::Controller,
            Self::Settings => IconName::Settings,
        }
    }

    pub const fn title(self, strings: &'static Strings) -> &'static str {
        match self {
            Self::Controls => strings.nav_controls,
            Self::Settings => strings.nav_settings,
        }
    }

    pub fn render(
        self,
        settings: &Entity<SettingsPage>,
        strings: &'static Strings,
        colors: Palette,
    ) -> AnyElement {
        let subtitle = match self {
            Self::Controls => strings.controls_subtitle,
            Self::Settings => return settings.clone().into_any_element(),
        };
        scaffold(self.title(strings), subtitle, colors, div()).into_any_element()
    }
}

/// Moldura comum: título, subtítulo e conteúdo.
fn scaffold(
    title: &'static str,
    subtitle: &'static str,
    colors: Palette,
    content: impl gpui::IntoElement,
) -> gpui::Div {
    scaffold_with(title, subtitle, None, colors, content)
}

/// Como [`scaffold`], com controles à direita do título.
fn scaffold_with(
    title: &'static str,
    subtitle: &'static str,
    actions: Option<Div>,
    colors: Palette,
    content: impl gpui::IntoElement,
) -> gpui::Div {
    div()
        .size_full()
        .p(px(28.))
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_end()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(12.))
                        .child(
                            div()
                                .text_size(px(22.))
                                .line_height(px(28.))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .line_height(px(22.))
                                .text_color(colors.text_muted)
                                .child(subtitle),
                        ),
                )
                .children(actions),
        )
        .child(content)
}
