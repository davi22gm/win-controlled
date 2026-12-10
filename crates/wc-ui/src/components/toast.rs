//! O aviso do resultado de uma ação, no alto e ao centro, longe dos botões do
//! rodapé. Uma pílula com o fundo dos cartões e um selo na cor do resultado.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, IntoElement, ParentElement as _, SharedString, Styled as _, div,
    ease_in_out, px,
};

use super::icon;
use crate::{assets::IconName, theme::Palette};

const FADE: Duration = Duration::from_millis(220);
const MARGIN: f32 = 18.;
/// O círculo em volta do ícone.
const BADGE: f32 = 26.;
/// De quanto acima o aviso desce ao aparecer.
const DROP: f32 = 12.;

/// `ok` escolhe entre sucesso e problema. `count` muda a cada aviso, para a
/// animação recomeçar. O pai precisa ser `relative`.
pub fn toast(
    name: &'static str,
    count: usize,
    ok: bool,
    message: impl Into<SharedString>,
    colors: Palette,
) -> impl IntoElement {
    let (symbol, tint) = if ok {
        (IconName::Check, colors.success)
    } else {
        (IconName::Warning, colors.warning)
    };
    // A cor do resultado fica só no selo e no contorno; o resto é o do app.
    let badge = div()
        .flex_none()
        .size(px(BADGE))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(tint.opacity(0.16))
        .child(icon(symbol, 14., tint));
    let notice = div()
        .max_w(px(520.))
        .flex()
        .items_center()
        .gap(px(10.))
        .pl(px(8.))
        .pr(px(18.))
        .py(px(8.))
        // Maior que a metade da altura de uma linha: vira uma pílula.
        .rounded(px(22.))
        .border_1()
        .border_color(tint.opacity(0.35))
        .bg(colors.raised)
        .text_color(colors.text)
        .text_size(px(13.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .shadow_lg()
        .child(badge)
        .child(div().min_w_0().child(message.into()));
    // A faixa de lado a lado só serve para centralizar.
    div()
        .absolute()
        .top(px(MARGIN))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .px(px(MARGIN))
        .child(notice)
        .with_animation(
            (name, count),
            Animation::new(FADE).with_easing(ease_in_out),
            |toast, progress| {
                toast
                    .opacity(progress)
                    .top(px(MARGIN - DROP * (1. - progress)))
            },
        )
}
