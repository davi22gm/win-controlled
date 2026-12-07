//! Dica que surge animada acima de um botão. A do GPUI aparece junto do
//! ponteiro; esta se prende ao elemento.

use std::time::Duration;

use gpui::{
    Anchor, Animation, AnimationExt as _, AnyElement, App, ElementId, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div, ease_in_out,
    prelude::FluentBuilder as _, px, relative,
};

use super::icon;
use crate::{assets::IconName, settings::Settings};

/// A espera antes de a dica aparecer, para um ponteiro de passagem não piscar
/// dicas.
const DELAY: Duration = Duration::from_millis(120);
/// A duração do aparecimento.
const FADE: Duration = Duration::from_millis(320);
/// Quanto a dica sobe enquanto aparece.
const RISE: f32 = 10.;
/// Acima de modais e menus.
const PRIORITY: usize = 3;

#[derive(IntoElement)]
pub struct Tooltip {
    id: ElementId,
    label: SharedString,
    child: AnyElement,
}

impl Tooltip {
    /// Envolve `child`, mostrando `label` acima dele.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        child: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            child: child.into_any_element(),
        }
    }
}

impl RenderOnce for Tooltip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = Settings::palette(window.appearance(), cx);
        let shown = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let visible = *shown.read(cx);
        let pressed = shown.clone();
        let label = self.label;

        div()
            .id(self.id)
            .relative()
            .flex_none()
            .on_hover(move |hovered, _, cx| {
                shown.update(cx, |shown, cx| {
                    *shown = *hovered;
                    cx.notify();
                });
            })
            // Um clique pode abrir algo por cima do botão; a dica sai antes.
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                pressed.update(cx, |shown, cx| {
                    *shown = false;
                    cx.notify();
                });
            })
            .child(self.child)
            .when(visible, |wrapper| {
                // A borda separa a dica de um fundo da mesma cor.
                let edge = colors.text_muted.opacity(0.45);
                let bubble = div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .max_w(px(300.))
                            .px(px(10.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(edge)
                            .bg(colors.raised)
                            .text_color(colors.text)
                            .text_size(px(12.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .shadow_lg()
                            .child(label),
                    )
                    .child(icon(IconName::Caret, 10., edge).mt(px(-3.)))
                    .relative()
                    .with_animation(
                        "tooltip",
                        // A espera faz parte da animação, ainda invisível.
                        Animation::new(DELAY + FADE),
                        |bubble, time| {
                            let wait = DELAY.as_secs_f32() / (DELAY + FADE).as_secs_f32();
                            // Acelera e freia, para o movimento ser percebido.
                            let progress = ease_in_out(((time - wait) / (1. - wait)).max(0.));
                            bubble.opacity(progress).top(px(RISE * (1. - progress)))
                        },
                    );
                wrapper.child(
                    // Um ponto no meio da borda de cima do botão.
                    div().absolute().top_0().left(relative(0.5)).child(
                        deferred(
                            anchored()
                                .anchor(Anchor::BottomCenter)
                                .snap_to_window_with_margin(px(6.))
                                .child(bubble),
                        )
                        .priority(PRIORITY),
                    ),
                )
            })
    }
}
