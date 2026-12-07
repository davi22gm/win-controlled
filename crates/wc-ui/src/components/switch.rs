//! Interruptor de ligar e desligar.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    ease_out_quint, prelude::FluentBuilder as _, px,
};

use crate::theme::Palette;

const WIDTH: f32 = 40.;
const HEIGHT: f32 = 22.;
const KNOB: f32 = 14.;
/// Folga entre o botão e a borda interna.
const INSET: f32 = (HEIGHT - 2. - KNOB) / 2.;
const SLIDE: Duration = Duration::from_millis(160);

/// Com `flip`, o botão desliza até a posição atual; cada novo valor reinicia o
/// movimento. Sem ele, é desenhado já no lugar. Desabilitado, aparece esmaecido e
/// não responde a cliques.
pub fn switch(
    id: impl Into<ElementId>,
    on: bool,
    enabled: bool,
    flip: Option<usize>,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let id: ElementId = id.into();
    let off_position = INSET;
    // A borda de 1 px ocupa dois pixels da largura.
    let on_position = WIDTH - 2. - KNOB - INSET;
    let (from, to) = if on {
        (off_position, on_position)
    } else {
        (on_position, off_position)
    };
    let (track, outline, knob_color) = if on {
        (colors.accent, colors.accent, colors.on_accent)
    } else {
        (colors.selected, colors.text_muted, colors.text_secondary)
    };

    let knob = div()
        .absolute()
        .top(px(INSET))
        .left(px(to))
        .size(px(KNOB))
        .rounded_full()
        .bg(knob_color);
    let knob = match flip {
        Some(flip) => knob
            .with_animation(
                (id.clone(), SharedString::from(format!("flip-{flip}"))),
                Animation::new(SLIDE).with_easing(ease_out_quint()),
                move |knob, progress| knob.left(px(from + (to - from) * progress)),
            )
            .into_any_element(),
        None => knob.into_any_element(),
    };

    div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .rounded_full()
        .border_1()
        .border_color(outline)
        .bg(track)
        .when(enabled, |switch| {
            switch
                .cursor_pointer()
                .hover(|style| style.opacity(0.85))
                .on_click(on_click)
        })
        .when(!enabled, |switch| switch.opacity(0.45))
        .child(knob)
}
