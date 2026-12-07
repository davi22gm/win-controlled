//! Caixa de seleção: mostra a opção atual e abre a lista das demais.

use gpui::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::icon;
/// Altura da caixa de seleção.
const HEIGHT: f32 = 34.;

use crate::{assets::IconName, theme::Palette};

/// A caixa em si. A lista é um `popover` com `menu_item`, colocado pelo chamador
/// em um elemento pai `relative`.
pub fn select(
    id: impl Into<ElementId>,
    label: SharedString,
    open: bool,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .w_full()
        .h(px(HEIGHT))
        .pl(px(12.))
        .pr(px(10.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(9.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .cursor_pointer()
        .hover(|style| style.bg(colors.hover))
        .when(open, |select| select.bg(colors.hover))
        .on_click(on_click)
        .child(div().flex_1().min_w_0().truncate().child(label))
        .child(icon(IconName::ChevronDown, 15., colors.text_secondary))
}
