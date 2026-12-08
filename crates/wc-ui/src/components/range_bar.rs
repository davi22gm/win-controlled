//! A barra de um gatilho ou analógico: quanto ele está sendo usado e, sobre ela,
//! os pontos de mínimo e máximo, que se arrastam.

use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, CursorStyle, DispatchPhase, HitboxBehavior, Hsla, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Styled as _, Window,
    canvas, fill, point, prelude::FluentBuilder as _, px, quad, size,
};
use wc_core::profile::Range;

use crate::theme::Palette;

/// A espessura do controle, atravessada.
const THICKNESS: f32 = 24.;
const TRACK: f32 = 8.;
const DOT: f32 = 14.;

/// `value` é o curso do aparelho, de 0 a 1: o preenchimento passa dos limites,
/// apagado fora deles. Em pé (`vertical`), o zero fica embaixo e a barra tem a
/// altura que o pai der. `dragging` é o ponto que o usuário arrasta, verdadeiro
/// para o máximo. Dois cliques num ponto o devolvem à ponta. Um clique ou arrasto
/// chama `on_change` com o ponto e o valor; soltar o botão chama `on_release`.
pub fn range_bar(
    vertical: bool,
    value: f32,
    range: Range,
    dragging: Option<bool>,
    colors: Palette,
    on_change: impl Fn(bool, u8, &mut Window, &mut App) + 'static,
    on_release: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let on_change = Rc::new(on_change);
    let on_release = Rc::new(on_release);

    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            paint(bounds, vertical, value, range, colors, window);
            window.set_cursor_style(CursorStyle::PointingHand, &hitbox);

            let change = Rc::clone(&on_change);
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && hitbox.is_hovered(window)
                {
                    let (x, length) = along(event.position, bounds, vertical);
                    let at = value_at(x, length);
                    let upper = nearest_is_max(at, range);
                    let (dot, rest) = if upper {
                        (range.max, 100)
                    } else {
                        (range.min, 0)
                    };
                    let at = match grabbed(x, length, dot) {
                        true if event.click_count == 2 => rest,
                        // Pegar o ponto não o move; só o arrasto.
                        true => dot,
                        false => at,
                    };
                    change(upper, at, window, cx);
                    cx.stop_propagation();
                }
            });

            if let Some(upper) = dragging {
                let release = Rc::clone(&on_release);
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    if event.pressed_button == Some(MouseButton::Left) {
                        let (x, length) = along(event.position, bounds, vertical);
                        on_change(upper, value_at(x, length), window, cx);
                    } else {
                        // O botão foi solto sem que o aviso chegasse.
                        release(window, cx);
                    }
                });
            }

            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    on_release(window, cx);
                }
            });
        },
    )
    .map(|bar| {
        if vertical {
            bar.h_full().w(px(THICKNESS))
        } else {
            bar.flex_1().min_w_0().h(px(THICKNESS))
        }
    })
}

/// Onde o ponteiro está a partir do começo da barra, e o comprimento dela.
fn along(position: Point<Pixels>, bounds: Bounds<Pixels>, vertical: bool) -> (Pixels, Pixels) {
    if vertical {
        (bounds.bottom() - position.y, bounds.size.height)
    } else {
        (position.x - bounds.left(), bounds.size.width)
    }
}

/// A porcentagem numa distância `x` do começo; os pontos não saem da barra.
fn value_at(x: Pixels, length: Pixels) -> u8 {
    let travel = length - px(DOT);
    if travel <= px(0.) {
        return 0;
    }
    let fraction = (x - px(DOT / 2.)) / travel;
    (fraction.clamp(0., 1.) * 100.).round() as u8
}

/// Se o ponteiro está sobre o ponto que marca `value`.
fn grabbed(x: Pixels, length: Pixels, value: u8) -> bool {
    let travel = (length - px(DOT)).max(px(0.));
    let center = px(DOT / 2.) + travel * (f32::from(value) / 100.);
    (x - center).abs() <= px(DOT / 2.)
}

/// Qual ponto um clique em `at` move.
fn nearest_is_max(at: u8, range: Range) -> bool {
    at.abs_diff(range.max) < at.abs_diff(range.min)
}

fn paint(
    bounds: Bounds<Pixels>,
    vertical: bool,
    value: f32,
    range: Range,
    colors: Palette,
    window: &mut Window,
) {
    let (_, length) = along(bounds.origin, bounds, vertical);
    let travel = (length - px(DOT)).max(px(0.));
    let middle = bounds.center();
    // O ponto do meio da barra na fração `at` do curso.
    let center = |at: f32| {
        let offset = px(DOT / 2.) + travel * at;
        if vertical {
            point(middle.x, bounds.bottom() - offset)
        } else {
            point(bounds.left() + offset, middle.y)
        }
    };
    let (min, max) = (f32::from(range.min) / 100., f32::from(range.max) / 100.);
    let value = value.clamp(0., 1.);

    let mut track = |from: f32, to: f32, color: Hsla| {
        if to > from {
            let (start, end, half) = (center(from), center(to), px(TRACK / 2.));
            let area = if vertical {
                Bounds::from_corners(point(end.x - half, end.y), point(start.x + half, start.y))
            } else {
                Bounds::from_corners(point(start.x, start.y - half), point(end.x, end.y + half))
            };
            window.paint_quad(fill(area, color).corner_radii(px(2.)));
        }
    };
    track(0., 1., colors.selected);
    // O trecho útil, mesmo em repouso.
    track(min, max, colors.accent.opacity(0.18));
    let faded = colors.accent.opacity(0.45);
    track(0., value.min(min), faded);
    track(min, value.min(max), colors.accent);
    track(max, value, faded);

    for at in [min, max] {
        let middle = center(at);
        let dot = Bounds::new(
            point(middle.x - px(DOT / 2.), middle.y - px(DOT / 2.)),
            size(px(DOT), px(DOT)),
        );
        window.paint_quad(quad(
            dot,
            px(DOT / 2.),
            colors.text,
            px(3.),
            colors.accent,
            BorderStyle::Solid,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dot_is_grabbed_only_over_it() {
        assert!(grabbed(px(7.), px(214.), 0));
        assert!(grabbed(px(112.), px(214.), 50));
        assert!(!grabbed(px(130.), px(214.), 50));
    }

    #[test]
    fn a_vertical_bar_starts_at_the_bottom() {
        let bounds = Bounds::new(point(px(0.), px(10.)), size(px(THICKNESS), px(114.)));
        let (x, length) = along(point(px(5.), px(117.)), bounds, true);
        assert_eq!(value_at(x, length), 0);
        let (x, length) = along(point(px(5.), px(17.)), bounds, true);
        assert_eq!(value_at(x, length), 100);
    }

    #[test]
    fn a_click_moves_the_closest_dot() {
        let range = Range { min: 20, max: 80 };
        assert!(!nearest_is_max(0, range));
        assert!(!nearest_is_max(49, range));
        assert!(nearest_is_max(51, range));
        assert!(nearest_is_max(100, range));
    }
}
