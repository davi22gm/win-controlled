//! As peças visuais que o instalador usa, para ter a mesma aparência do app.

use gpui::{App, ClickEvent, IntoElement, Window};

use crate::components::{ButtonStyle, button};
pub use crate::{
    assets::{Assets, IconName},
    components::{TITLE_BAR_HEIGHT, dialog_controls, icon, switch},
    shell::FONT_FAMILY,
    theme::{Palette, ThemeMode},
};

/// Botão de ação principal, com um ícone opcional depois do texto.
pub fn primary_button(
    id: &'static str,
    label: &'static str,
    trailing: Option<IconName>,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    // Hoje o texto basta; o ícone mantém a assinatura de quem chama.
    let _ = trailing;
    button(id, label, ButtonStyle::Primary, true, colors, on_click)
}

pub fn secondary_button(
    id: &'static str,
    label: &'static str,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    button(id, label, ButtonStyle::Secondary, true, colors, on_click)
}
