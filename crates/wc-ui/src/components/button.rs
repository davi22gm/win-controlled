//! Botões de texto e de ícone.

use gpui::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{Tooltip, icon};
use crate::{assets::IconName, theme::Palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    /// A ação principal, como salvar.
    Primary,
    Secondary,
    /// Apaga algo.
    Danger,
}

/// Desligado, o botão fica apagado e não responde.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    style: ButtonStyle,
    enabled: bool,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (background, border, text) = match style {
        ButtonStyle::Primary => (colors.accent, colors.accent, colors.on_accent),
        ButtonStyle::Secondary => (colors.raised, colors.border, colors.text),
        ButtonStyle::Danger => (colors.danger, colors.danger, colors.on_danger),
    };

    div()
        .id(id)
        .flex_none()
        .h(px(32.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(9.))
        .border_1()
        .border_color(border)
        .bg(background)
        .text_color(text)
        .text_size(px(12.5))
        .when(!enabled, |button| button.opacity(0.4))
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(|style| style.opacity(0.85))
                .on_click(on_click)
        })
        .child(label.into())
}

/// Botão só com ícone, explicado por uma dica. Desligado, fica apagado e não
/// responde.
pub fn icon_button(
    id: impl Into<ElementId>,
    name: IconName,
    tooltip: &'static str,
    enabled: bool,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    any_icon_button(id, name, tooltip, enabled, true, colors, on_click)
}

/// Como [`icon_button`], sem moldura, para as ações de uma linha de lista.
pub fn row_icon_button(
    id: impl Into<ElementId>,
    name: IconName,
    tooltip: &'static str,
    enabled: bool,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    any_icon_button(id, name, tooltip, enabled, false, colors, on_click)
}

fn any_icon_button(
    id: impl Into<ElementId>,
    name: IconName,
    tooltip: &'static str,
    enabled: bool,
    framed: bool,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let id = id.into();
    let button = div()
        .id(id.clone())
        .size(px(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(9.))
        .when(framed, |button| {
            button
                .border_1()
                .border_color(colors.border)
                .bg(colors.raised)
        })
        .when(!enabled, |button| {
            button.opacity(if framed { 0.4 } else { 0.25 })
        })
        .when(enabled, |button| {
            button
                .cursor_pointer()
                // Sem moldura, o fundo precisa se destacar do realce da linha.
                .hover(|style| style.bg(if framed { colors.hover } else { colors.border }))
                .on_click(on_click)
        })
        .child(icon(name, 15., colors.text_secondary));
    Tooltip::new(id, tooltip, button)
}
