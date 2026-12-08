//! Controle deslizante de 0 a 100. Veio do Mixer-E, sem as partes de áudio.

use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, CursorStyle, DispatchPhase, HitboxBehavior, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Styled as _, Window, canvas, fill, point,
    px, quad, size,
};

use crate::theme::Palette;

const HEIGHT: f32 = 24.;
const TRACK: f32 = 4.;
const THUMB: f32 = 14.;
const MAX: u8 = 100;

/// Um clique ou arrasto chama `on_change` com o valor sob o ponteiro. Soltar o
/// botão chama `on_release`, que pode vir mesmo sem um arrasto neste controle.
pub fn slider(
    value: u8,
    // Verdadeiro enquanto o usuário o arrasta, mesmo fora dele.
    dragging: bool,
    colors: Palette,
    on_change: impl Fn(u8, &mut Window, &mut App) + 'static,
    on_release: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let on_change = Rc::new(on_change);
    let on_release = Rc::new(on_release);

    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            paint(bounds, value, colors, window);
            window.set_cursor_style(CursorStyle::PointingHand, &hitbox);

            let change = Rc::clone(&on_change);
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && hitbox.is_hovered(window)
                {
                    change(value_at(event.position.x, bounds), window, cx);
                    cx.stop_propagation();
                }
            });

            if dragging {
                let release = Rc::clone(&on_release);
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    if event.pressed_button == Some(MouseButton::Left) {
                        on_change(value_at(event.position.x, bounds), window, cx);
                    } else {
                        // O botão foi solto sem que o aviso chegasse.
                        release(window, cx);
                    }
                });
            }

            // Registrado sempre: um clique rápido pode soltar o botão antes de o
            // controle ser redesenhado como arrastado.
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    on_release(window, cx);
                }
            });
        },
    )
    .flex_1()
    .min_w_0()
    .h(px(HEIGHT))
}

/// O valor correspondente a uma posição horizontal. O centro do botão percorre o
/// trilho de ponta a ponta sem sair do controle.
fn value_at(x: Pixels, bounds: Bounds<Pixels>) -> u8 {
    let travel = bounds.size.width - px(THUMB);
    if travel <= px(0.) {
        return 0;
    }
    let fraction = (x - bounds.left() - px(THUMB / 2.)) / travel;
    (fraction.clamp(0., 1.) * f32::from(MAX)).round() as u8
}

fn paint(bounds: Bounds<Pixels>, value: u8, colors: Palette, window: &mut Window) {
    let travel = (bounds.size.width - px(THUMB)).max(px(0.));
    let start = bounds.left() + px(THUMB / 2.);
    let length = travel * (f32::from(value.min(MAX)) / f32::from(MAX));
    let middle = bounds.top() + bounds.size.height / 2.;

    for (width, color) in [(travel, colors.selected), (length, colors.accent)] {
        let area = Bounds::new(
            point(start, middle - px(TRACK / 2.)),
            size(width, px(TRACK)),
        );
        window.paint_quad(fill(area, color).corner_radii(px(TRACK / 2.)));
    }
    let thumb = Bounds::new(
        point(start + length - px(THUMB / 2.), middle - px(THUMB / 2.)),
        size(px(THUMB), px(THUMB)),
    );
    window.paint_quad(quad(
        thumb,
        px(THUMB / 2.),
        colors.accent,
        px(3.),
        colors.raised,
        BorderStyle::Solid,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_position_becomes_a_value() {
        let bounds = Bounds::new(point(px(10.), px(0.)), size(px(214.), px(HEIGHT)));

        assert_eq!(value_at(px(0.), bounds), 0);
        assert_eq!(value_at(px(117.), bounds), 50);
        assert_eq!(value_at(px(900.), bounds), 100);
    }
}
