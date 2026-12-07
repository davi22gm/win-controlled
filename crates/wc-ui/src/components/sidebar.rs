use gpui::{
    App, AppContext as _, ClickEvent, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{SIDEBAR_WIDTH, Tooltip, icon};
use crate::{assets::IconName, theme::Palette};

/// Botão de navegação da barra lateral, com indicador na borda quando ativo.
pub fn sidebar_item(
    id: &'static str,
    name: IconName,
    label: &'static str,
    active: bool,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label = SharedString::new_static(label);

    div()
        .relative()
        .w(px(SIDEBAR_WIDTH))
        .flex()
        .justify_center()
        .when(active, |row| {
            row.child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(11.))
                    .w(px(3.))
                    .h(px(18.))
                    .rounded_r(px(3.))
                    .bg(colors.accent),
            )
        })
        .child(
            div()
                .id(id)
                .size(px(40.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(11.))
                .cursor_pointer()
                .when(active, |button| button.bg(colors.selected))
                .when(!active, |button| {
                    button.hover(|style| style.bg(colors.hover))
                })
                .tooltip(move |_, cx| cx.new(|_| Tooltip::new(label.clone())).into())
                .on_click(on_click)
                .child(icon(
                    name,
                    19.,
                    if active {
                        colors.text
                    } else {
                        colors.text_muted
                    },
                )),
        )
}

/// Aba de navegação da barra superior: ícone e nome, com o fundo marcado quando
/// ativa.
pub fn nav_tab(
    id: &'static str,
    name: IconName,
    label: &'static str,
    active: bool,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let color = if active {
        colors.text
    } else {
        colors.text_muted
    };

    div()
        .id(id)
        .h(px(34.))
        .px(px(12.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(10.))
        .cursor_pointer()
        .text_size(px(13.))
        .text_color(color)
        .when(active, |tab| tab.bg(colors.selected))
        .when(!active, |tab| tab.hover(|style| style.bg(colors.hover)))
        .on_click(on_click)
        .child(icon(name, 17., color))
        .child(label)
}
