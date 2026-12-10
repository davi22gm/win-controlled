//! Páginas navegáveis pelo menu. Cada uma tem módulo próprio e é uma `Entity`.

mod backups;
mod controls;
mod screenshots;
mod search;
mod settings;
mod utilities;

use gpui::{AnyElement, Div, Entity, IntoElement as _, ParentElement as _, Styled as _, div, px};
use wc_core::PagePreference;

use crate::{assets::IconName, i18n::Strings, theme::Palette};

pub use backups::BackupsPage;
pub use controls::ControlsPage;
pub use screenshots::{ScreenshotsPage, folder as screenshot_folder};
pub use settings::SettingsPage;
pub use utilities::UtilitiesPage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Controls,
    Screenshots,
    Backups,
    Utilities,
    Settings,
}

impl Page {
    pub const fn from_preference(preference: PagePreference) -> Self {
        match preference {
            PagePreference::Controls => Self::Controls,
            PagePreference::Screenshots => Self::Screenshots,
            PagePreference::Backups => Self::Backups,
            PagePreference::Utilities => Self::Utilities,
            PagePreference::Settings => Self::Settings,
        }
    }

    pub const fn preference(self) -> PagePreference {
        match self {
            Self::Controls => PagePreference::Controls,
            Self::Screenshots => PagePreference::Screenshots,
            Self::Backups => PagePreference::Backups,
            Self::Utilities => PagePreference::Utilities,
            Self::Settings => PagePreference::Settings,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Controls => "page-controls",
            Self::Screenshots => "page-screenshots",
            Self::Backups => "page-backups",
            Self::Utilities => "page-utilities",
            Self::Settings => "page-settings",
        }
    }

    pub const fn icon(self) -> IconName {
        match self {
            Self::Controls => IconName::Controller,
            Self::Screenshots => IconName::Camera,
            Self::Backups => IconName::Backups,
            Self::Utilities => IconName::Wrench,
            Self::Settings => IconName::Settings,
        }
    }

    pub const fn title(self, strings: &'static Strings) -> &'static str {
        match self {
            Self::Controls => strings.nav_controls,
            Self::Screenshots => strings.nav_screenshots,
            Self::Backups => strings.nav_backups,
            Self::Utilities => strings.nav_utilities,
            Self::Settings => strings.nav_settings,
        }
    }

    pub fn render(
        self,
        controls: &Entity<ControlsPage>,
        screenshots: &Entity<ScreenshotsPage>,
        backups: &Entity<BackupsPage>,
        utilities: &Entity<UtilitiesPage>,
        settings: &Entity<SettingsPage>,
    ) -> AnyElement {
        match self {
            Self::Controls => controls.clone().into_any_element(),
            Self::Screenshots => screenshots.clone().into_any_element(),
            Self::Backups => backups.clone().into_any_element(),
            Self::Utilities => utilities.clone().into_any_element(),
            Self::Settings => settings.clone().into_any_element(),
        }
    }
}

/// Moldura comum: título, subtítulo e conteúdo.
fn scaffold(
    title: &'static str,
    subtitle: &'static str,
    colors: Palette,
    content: impl gpui::IntoElement,
) -> Div {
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
                ),
        )
        .child(content)
}
