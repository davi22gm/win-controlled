//! Janela modal sobre o app. Veio do Mixer-E.

use gpui::{
    App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Styled as _,
    Window, anchored, deferred, div, point, px,
};

use super::TITLE_BAR_HEIGHT;
use crate::theme::Palette;

const WIDTH: f32 = 640.;

/// Escurece o app, bloqueia o que está atrás e centraliza uma caixa com
/// `content`. Um clique fora dela chama `on_dismiss`. A barra de título fica de
/// fora, para a janela continuar podendo ser movida e fechada.
pub fn modal<F: Fn(&mut Window, &mut App) + 'static>(
    window: &Window,
    colors: Palette,
    content: Div,
    on_dismiss: F,
) -> impl IntoElement + use<F> {
    let viewport = window.viewport_size();
    let top = px(TITLE_BAR_HEIGHT);

    deferred(
        anchored().position(point(px(0.), top)).child(
            div()
                .id("modal-backdrop")
                .w(viewport.width)
                .h(viewport.height - top)
                .p(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::black().opacity(0.55))
                .occlude()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    on_dismiss(window, cx);
                })
                .child(
                    content
                        // Os cliques na caixa não chegam ao fundo.
                        .occlude()
                        .w(px(WIDTH))
                        .max_w_full()
                        .p(px(20.))
                        .rounded(px(14.))
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.raised)
                        .shadow_lg(),
                ),
        ),
    )
}
