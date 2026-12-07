//! Menu suspenso ancorado a um botão.

use gpui::{
    Anchor, App, ClickEvent, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    anchored, deferred, div, point, prelude::FluentBuilder as _, px,
};

use super::icon;
use crate::{assets::IconName, theme::Palette};

/// Camada flutuante: um fundo invisível que fecha o menu em qualquer clique fora
/// dele, e o menu alinhado à direita do elemento pai (que deve ser `relative`).
pub fn popover(
    window: &Window,
    content: Div,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let viewport = window.viewport_size();

    div()
        .absolute()
        .right_0()
        .top_full()
        .child(
            deferred(
                anchored().position(point(px(0.), px(0.))).child(
                    div()
                        .id("popover-backdrop")
                        .w(viewport.width)
                        .h(viewport.height)
                        .occlude()
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            on_dismiss(window, cx);
                        }),
                ),
            )
            .priority(1),
        )
        .child(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .snap_to_window_with_margin(px(8.))
                    .child(content),
            )
            .priority(2),
        )
}

/// Caixa do menu, com título.
pub fn menu(title: &'static str, colors: Palette) -> Div {
    div()
        .occlude()
        .mt(px(6.))
        .min_w(px(220.))
        .p(px(6.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .rounded(px(12.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.raised)
        .shadow_lg()
        .child(
            div()
                .px(px(8.))
                .py(px(4.))
                .text_size(px(11.))
                .text_color(colors.text_muted)
                .child(title),
        )
}

pub fn menu_item(
    id: impl Into<ElementId>,
    name: Option<IconName>,
    label: impl Into<SharedString>,
    selected: bool,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .h(px(32.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(px(7.))
        .cursor_pointer()
        .hover(|style| style.bg(colors.hover))
        .on_click(on_click)
        .when_some(name, |item, name| {
            item.child(icon(name, 15., colors.text_secondary))
        })
        .child(div().flex_1().min_w_0().truncate().child(label.into()))
        .child(div().w(px(14.)).when(selected, |slot| {
            slot.child(icon(IconName::Check, 14., colors.accent))
        }))
}

/// Item de menu que pode explicar, abaixo do nome, a consequência da escolha.
pub fn menu_choice(
    id: impl Into<ElementId>,
    label: &'static str,
    warning: Option<&'static str>,
    selected: bool,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(8.))
        .py(px(7.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(px(7.))
        .cursor_pointer()
        .hover(|style| style.bg(colors.hover))
        .on_click(on_click)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(label)
                .when_some(warning, |column, warning| {
                    column.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(colors.warning)
                            .child(warning),
                    )
                }),
        )
        .child(div().w(px(14.)).when(selected, |slot| {
            slot.child(icon(IconName::Check, 14., colors.accent))
        }))
}
