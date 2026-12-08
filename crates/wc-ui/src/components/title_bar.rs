//! Peças da barra de título desenhada pelo app.

use gpui::{
    Div, Hsla, InteractiveElement as _, ParentElement as _, Stateful, Styled as _, Window,
    WindowControlArea, div, prelude::FluentBuilder as _, px,
};

use super::{TITLE_BAR_HEIGHT, icon};
use crate::{assets::IconName, theme::Palette};

/// Botão compacto da barra de título. Chame `.on_click` no retorno.
pub fn title_bar_button(id: &'static str, open: bool, colors: Palette) -> Stateful<Div> {
    div()
        .id(id)
        // Impede que o clique seja tratado como arrasto da janela.
        .occlude()
        .h(px(30.))
        .min_w(px(32.))
        .px(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(px(8.))
        .cursor_pointer()
        .when(open, |button| button.bg(colors.selected))
        .when(!open, |button| button.hover(|style| style.bg(colors.hover)))
}

/// Botões minimizar, maximizar/restaurar e fechar.
///
/// No Windows o próprio sistema executa a ação a partir da área declarada, o que
/// preserva o menu de layouts de encaixe (Snap Layouts) no botão maximizar.
pub fn window_controls(window: &Window, colors: Palette) -> Div {
    let maximize = if window.is_maximized() {
        IconName::Restore
    } else {
        IconName::Maximize
    };

    div()
        .flex()
        .h_full()
        .child(control(
            "window-minimize",
            IconName::Minimize,
            WindowControlArea::Min,
            colors.hover,
            colors.text_secondary,
        ))
        .child(control(
            "window-maximize",
            maximize,
            WindowControlArea::Max,
            colors.hover,
            colors.text_secondary,
        ))
        .child(close_control(colors))
}

/// Só minimizar e fechar, para uma janela de tamanho fixo.
pub fn dialog_controls(colors: Palette) -> Div {
    div()
        .flex()
        .h_full()
        .child(control(
            "window-minimize",
            IconName::Minimize,
            WindowControlArea::Min,
            colors.hover,
            colors.text_secondary,
        ))
        .child(close_control(colors))
}

fn control(
    id: &'static str,
    name: IconName,
    area: WindowControlArea,
    hover: Hsla,
    color: Hsla,
) -> Stateful<Div> {
    control_frame(id, area)
        .hover(move |style| style.bg(hover))
        .child(icon(name, 10., color))
}

fn close_control(colors: Palette) -> Stateful<Div> {
    // O ícone fica branco quando o fundo vermelho aparece.
    control_frame("window-close", WindowControlArea::Close)
        .group("window-close")
        .hover(move |style| style.bg(colors.danger))
        .child(
            icon(IconName::Close, 10., colors.text_secondary)
                .group_hover("window-close", move |style| {
                    style.text_color(colors.on_danger)
                }),
        )
}

fn control_frame(id: &'static str, area: WindowControlArea) -> Stateful<Div> {
    div()
        .id(id)
        .occlude()
        .window_control_area(area)
        .w(px(46.))
        .h(px(TITLE_BAR_HEIGHT))
        .flex()
        .items_center()
        .justify_center()
}
