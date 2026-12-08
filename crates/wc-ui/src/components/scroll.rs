//! Área rolável com uma barra fina que aparece sobre o conteúdo, como nos
//! aplicativos modernos: arrasta-se o polegar ou clica-se na faixa.

use std::{cell::Cell, rc::Rc};

use gpui::{
    Bounds, DispatchPhase, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, canvas, div, fill, point, px, size,
};

use crate::theme::Palette;

/// Largura da faixa que reage ao mouse.
const TRACK_WIDTH: f32 = 14.;
/// Largura do polegar em repouso e com o mouse sobre ele.
const THUMB_WIDTH: f32 = 6.;
const THUMB_WIDTH_ACTIVE: f32 = 9.;
/// Menor altura do polegar, para ele continuar fácil de pegar.
const MIN_THUMB: f32 = 36.;
/// Espaço entre o polegar e a borda direita.
const EDGE: f32 = 2.;

/// O que a barra precisa lembrar entre um desenho e outro.
#[derive(Clone, Default)]
pub struct ScrollbarState {
    handle: ScrollHandle,
    /// Onde, dentro do polegar, o mouse o segura enquanto ele é arrastado.
    grab: Rc<Cell<Option<f32>>>,
    hover: Rc<Cell<bool>>,
}

impl ScrollbarState {
    /// Se falta menos que `margin` pixels para o fim do conteúdo.
    pub fn near_end(&self, margin: f32) -> bool {
        let max = f32::from(self.handle.max_offset().y);
        max > 0. && max + f32::from(self.handle.offset().y) <= margin
    }
}

/// A posição e a altura do polegar numa faixa de `track` pixels, para uma área
/// visível de `viewport` com `max` pixels além dela, já rolada `scrolled`.
/// `None` quando não há o que rolar.
fn thumb(track: f32, viewport: f32, max: f32, scrolled: f32) -> Option<(f32, f32)> {
    if max <= 0.5 || track <= 0. || viewport <= 0. {
        return None;
    }
    let height = (track * viewport / (viewport + max)).clamp(MIN_THUMB.min(track), track);
    let top = (track - height) * (scrolled / max).clamp(0., 1.);
    Some((top, height))
}

/// A rolagem correspondente a um polegar com o topo em `top`.
fn scrolled_for(track: f32, height: f32, max: f32, top: f32) -> f32 {
    let free = track - height;
    if free <= 0. {
        return 0.;
    }
    max * (top / free).clamp(0., 1.)
}

/// Uma área que rola na vertical e ocupa o espaço disponível, com a barra.
pub fn scroll_area(
    id: impl Into<ElementId>,
    state: &ScrollbarState,
    colors: Palette,
    content: impl IntoElement,
) -> Div {
    let handle = state.handle.clone();
    let grab = Rc::clone(&state.grab);
    let hover = Rc::clone(&state.hover);
    let bar = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let viewport = f32::from(handle.bounds().size.height);
            let max = f32::from(handle.max_offset().y);
            let scrolled = -f32::from(handle.offset().y);
            let track = f32::from(bounds.size.height);
            let Some((top, height)) = thumb(track, viewport, max, scrolled) else {
                return;
            };

            let active = grab.get().is_some() || hover.get();
            let width = if active {
                THUMB_WIDTH_ACTIVE
            } else {
                THUMB_WIDTH
            };
            let alpha = if active { 0.65 } else { 0.35 };
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(bounds.right() - px(EDGE + width), bounds.top() + px(top)),
                        size(px(width), px(height)),
                    ),
                    colors.text_muted.opacity(alpha),
                )
                .corner_radii(px(width / 2.)),
            );

            let hit = Bounds::new(
                point(bounds.left(), bounds.top() + px(top)),
                size(bounds.size.width, px(height)),
            );
            // Move o polegar para que o mouse o segure em `grab`.
            let drag_to = {
                let handle = handle.clone();
                move |y: Pixels, grab: f32, window: &mut gpui::Window| {
                    let wanted = f32::from(y - bounds.top()) - grab;
                    let target = scrolled_for(track, height, max, wanted);
                    handle.set_offset(point(handle.offset().x, px(-target)));
                    window.refresh();
                }
            };

            window.on_mouse_event({
                let (grab, drag_to) = (Rc::clone(&grab), drag_to.clone());
                move |event: &MouseDownEvent, phase, window, _| {
                    if phase != DispatchPhase::Bubble
                        || event.button != MouseButton::Left
                        || !bounds.contains(&event.position)
                    {
                        return;
                    }
                    // Fora do polegar, ele salta para o centro do clique.
                    let held = if hit.contains(&event.position) {
                        f32::from(event.position.y - hit.top())
                    } else {
                        height / 2.
                    };
                    grab.set(Some(held));
                    drag_to(event.position.y, held, window);
                }
            });
            window.on_mouse_event({
                let (grab, hover) = (Rc::clone(&grab), Rc::clone(&hover));
                move |event: &MouseMoveEvent, _, window, _| {
                    if let Some(held) = grab.get() {
                        drag_to(event.position.y, held, window);
                    } else {
                        let over = hit.contains(&event.position);
                        if hover.replace(over) != over {
                            window.refresh();
                        }
                    }
                }
            });
            window.on_mouse_event({
                let grab = Rc::clone(&grab);
                move |_: &MouseUpEvent, _, window, _| {
                    if grab.take().is_some() {
                        window.refresh();
                    }
                }
            });
        },
    )
    .absolute()
    .top(px(2.))
    .bottom(px(2.))
    .right_0()
    .w(px(TRACK_WIDTH));

    div()
        .relative()
        .flex_1()
        .min_h_0()
        .child(
            div()
                .id(id)
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .overflow_y_scroll()
                .track_scroll(&state.handle)
                .child(content),
        )
        .child(bar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_no_thumb_without_anything_to_scroll() {
        assert_eq!(thumb(500., 500., 0., 0.), None);
    }

    #[test]
    fn the_thumb_is_proportional_and_moves_with_the_scroll() {
        // Metade do conteúdo visível: polegar com metade da faixa.
        let (top, height) = thumb(400., 500., 500., 0.).unwrap();
        assert!((height - 200.).abs() < 0.01 && top == 0.);

        let (top, height) = thumb(400., 500., 500., 500.).unwrap();
        assert!((top + height - 400.).abs() < 0.01);
    }

    #[test]
    fn a_tiny_viewport_keeps_a_grabbable_thumb() {
        let (_, height) = thumb(400., 100., 10_000., 0.).unwrap();
        assert_eq!(height, MIN_THUMB);
    }

    #[test]
    fn dragging_maps_back_to_the_scroll_and_stays_in_range() {
        let (track, viewport, max) = (400., 500., 500.);
        let (_, height) = thumb(track, viewport, max, 0.).unwrap();

        assert_eq!(scrolled_for(track, height, max, 0.), 0.);
        assert_eq!(scrolled_for(track, height, max, 1_000.), max);
        assert_eq!(scrolled_for(track, height, max, -50.), 0.);
        let middle = scrolled_for(track, height, max, (track - height) / 2.);
        assert!((middle - max / 2.).abs() < 0.01);
    }
}
