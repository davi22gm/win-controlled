//! O visualizador de um print: zoom pela roda do mouse, arrasto e setas nas
//! laterais para passar ao anterior e ao próximo.

use std::{path::PathBuf, sync::Arc};

use gpui::{
    AppContext as _, Context, Div, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Point, RenderImage, ScrollDelta,
    ScrollEvent, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Task, Window,
    anchored, deferred, div, img, point, prelude::FluentBuilder as _, px,
};

use super::{ScreenshotsPage, load_full};
use crate::{
    components::{ButtonStyle, TITLE_BAR_HEIGHT, button},
    i18n::Strings,
    theme::Palette,
};

const BAR: f32 = 56.;
const MAX_ZOOM: f32 = 8.;
/// Quanto um passo da roda amplia.
const WHEEL: f32 = 1.2;

pub struct Viewer {
    pub path: PathBuf,
    /// A imagem inteira; `None` enquanto carrega ou se não pôde ser lida.
    picture: Option<Arc<RenderImage>>,
    failed: bool,
    zoom: f32,
    /// O quanto a imagem está deslocada do centro.
    pan: (f32, f32),
    /// Onde o ponteiro estava no último passo de um arrasto.
    dragging: Option<Point<Pixels>>,
    _loading: Task<()>,
}

/// O maior tamanho da imagem que cabe na área, sem ampliar.
fn fit(image: (f32, f32), area: (f32, f32)) -> (f32, f32) {
    let scale = (area.0 / image.0).min(area.1 / image.1).min(1.);
    (image.0 * scale, image.1 * scale)
}

/// O deslocamento que não deixa sobrar fundo de um lado com imagem fora do outro.
fn clamp_pan(pan: (f32, f32), shown: (f32, f32), area: (f32, f32)) -> (f32, f32) {
    let limit = |shown: f32, area: f32| ((shown - area) / 2.).max(0.);
    let (x, y) = (limit(shown.0, area.0), limit(shown.1, area.1));
    (pan.0.clamp(-x, x), pan.1.clamp(-y, y))
}

/// O zoom novo e o deslocamento que mantém sob o ponteiro (`at`, a partir do
/// centro da área) o mesmo ponto da imagem.
fn zoom_at(zoom: f32, pan: (f32, f32), at: (f32, f32), factor: f32) -> (f32, (f32, f32)) {
    let next = (zoom * factor).clamp(1., MAX_ZOOM);
    let ratio = next / zoom;
    (
        next,
        (at.0 - (at.0 - pan.0) * ratio, at.1 - (at.1 - pan.1) * ratio),
    )
}

/// A área da imagem: a janela sem a barra de título e a do visualizador.
fn area(window: &Window) -> (f32, f32) {
    let viewport = window.viewport_size();
    (
        viewport.width.as_f32(),
        (viewport.height.as_f32() - TITLE_BAR_HEIGHT - BAR).max(1.),
    )
}

impl ScreenshotsPage {
    /// Mostra o print `path`, com a imagem anterior liberada.
    pub(super) fn view(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.close_viewer(cx);
        let reading = path.clone();
        let loading = cx.spawn(async move |this, cx| {
            let opened = reading.clone();
            let picture = cx.background_spawn(async move { load_full(&opened) }).await;
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                if let Some(viewer) = &mut this.viewer
                    && viewer.path == reading
                {
                    viewer.failed = picture.is_none();
                    viewer.picture = picture;
                    cx.notify();
                }
            });
        });
        self.viewer = Some(Viewer {
            path,
            picture: None,
            failed: false,
            zoom: 1.,
            pan: (0., 0.),
            dragging: None,
            _loading: loading,
        });
        cx.notify();
    }

    pub fn close_viewer(&mut self, cx: &mut Context<Self>) {
        if let Some(viewer) = self.viewer.take() {
            if let Some(picture) = viewer.picture {
                cx.drop_image(picture, None);
            }
            cx.notify();
        }
    }

    /// A posição do print aberto entre os do filtro.
    fn position(&self, cx: &Context<Self>) -> Option<usize> {
        let path = &self.viewer.as_ref()?.path;
        self.matching(cx).iter().position(|shot| shot.path == *path)
    }

    /// Passa ao print mais novo (-1) ou ao mais antigo (1).
    fn walk(&mut self, step: isize, cx: &mut Context<Self>) {
        let next = self.position(cx).and_then(|at| {
            let next = at.checked_add_signed(step)?;
            self.matching(cx).get(next).map(|shot| shot.path.clone())
        });
        if let Some(path) = next {
            self.view(path, cx);
        }
    }

    fn scroll_zoom(&mut self, event: &ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        let area = area(window);
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        let turn = match event.delta {
            ScrollDelta::Lines(lines) => lines.y,
            ScrollDelta::Pixels(pixels) => pixels.y.as_f32() / 40.,
        };
        if turn == 0. {
            return;
        }
        let at = (
            event.position.x.as_f32() - area.0 / 2.,
            event.position.y.as_f32() - TITLE_BAR_HEIGHT - BAR - area.1 / 2.,
        );
        let factor = if turn > 0. { WHEEL } else { 1. / WHEEL };
        (viewer.zoom, viewer.pan) = zoom_at(viewer.zoom, viewer.pan, at, factor);
        cx.notify();
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(viewer) = &mut self.viewer else {
            return;
        };
        let Some(last) = viewer.dragging else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            viewer.dragging = None;
            return;
        }
        viewer.pan.0 += (event.position.x - last.x).as_f32();
        viewer.pan.1 += (event.position.y - last.y).as_f32();
        viewer.dragging = Some(event.position);
        cx.notify();
    }

    pub(super) fn render_viewer(
        &mut self,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let at = self.position(cx);
        let count = self.matching(cx).len();
        let area = area(window);
        let viewer = self.viewer.as_mut()?;

        let picture = viewer.picture.as_ref().map(|picture| {
            let size = picture.size(0);
            let fitted = fit((size.width.0 as f32, size.height.0 as f32), area);
            let shown = (fitted.0 * viewer.zoom, fitted.1 * viewer.zoom);
            viewer.pan = clamp_pan(viewer.pan, shown, area);
            img(Arc::clone(picture))
                .absolute()
                .left(px((area.0 - shown.0) / 2. + viewer.pan.0))
                .top(px((area.1 - shown.1) / 2. + viewer.pan.1))
                .w(px(shown.0))
                .h(px(shown.1))
                .object_fit(gpui::ObjectFit::Fill)
        });
        let message = if viewer.failed {
            Some(strings.shots_error)
        } else {
            viewer.picture.is_none().then_some(strings.shots_loading)
        };
        let name = viewer
            .path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let zoom = format!("{:.0}%", viewer.zoom * 100.);
        let path = viewer.path.clone();

        let bar = div()
            .h(px(BAR))
            .flex_none()
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(12.))
            .border_b_1()
            .border_color(colors.border)
            .bg(colors.surface)
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(
                div()
                    .text_color(colors.text_muted)
                    .child(format!("{}/{count} · {zoom}", at.map_or(0, |at| at + 1))),
            )
            .child(button(
                "viewer-reveal",
                strings.shots_reveal,
                ButtonStyle::Secondary,
                true,
                colors,
                cx.listener(move |_, _, _, cx| cx.reveal_path(&path)),
            ))
            .child(button(
                "viewer-close",
                strings.profile_close,
                ButtonStyle::Secondary,
                true,
                colors,
                cx.listener(|this, _, _, cx| this.close_viewer(cx)),
            ));

        let arrow = |id: &'static str, label: &'static str, enabled: bool| -> Div {
            div()
                .absolute()
                .top_0()
                .h_full()
                .flex()
                .items_center()
                .child(
                    div()
                        .size(px(48.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.raised.opacity(0.9))
                        .text_size(px(24.))
                        .when(!enabled, |arrow| arrow.opacity(0.3))
                        .child(div().id(id).child(label)),
                )
        };
        let previous = at.is_some_and(|at| at > 0);
        let next = at.is_some_and(|at| at + 1 < count);

        let stage = div()
            .id("viewer-stage")
            .relative()
            .w(px(area.0))
            .h(px(area.1))
            .overflow_hidden()
            .bg(colors.background)
            .when(viewer.zoom > 1., |stage| stage.cursor_move())
            .on_scroll(cx.listener(|this, event, window, cx| {
                this.scroll_zoom(event, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _| {
                    if let Some(viewer) = &mut this.viewer {
                        viewer.dragging = Some(event.position);
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event, _, cx| this.drag(event, cx)))
            .children(picture)
            .children(message.map(|message| {
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(colors.text_muted)
                    .child(message)
            }))
            .child(
                arrow("viewer-previous-label", "‹", previous)
                    .left(px(16.))
                    .id("viewer-previous")
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| this.walk(-1, cx))),
            )
            .child(
                arrow("viewer-next-label", "›", next)
                    .right(px(16.))
                    .id("viewer-next")
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| this.walk(1, cx))),
            );

        Some(deferred(
            anchored()
                .position(point(px(0.), px(TITLE_BAR_HEIGHT)))
                .child(
                    div()
                        .occlude()
                        .flex()
                        .flex_col()
                        .w(px(area.0))
                        .text_color(colors.text)
                        .text_size(px(13.))
                        .child(bar)
                        .child(stage),
                ),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let (zoom, pan) = zoom_at(1., (0., 0.), (100., -50.), 2.);
        assert_eq!((zoom, pan), (2., (-100., 50.)));
        assert_eq!(zoom_at(1., (0., 0.), (0., 0.), 0.5).0, 1.);
        assert_eq!(zoom_at(8., (0., 0.), (0., 0.), 2.).0, MAX_ZOOM);
    }

    #[test]
    fn the_image_fits_and_does_not_wander_off() {
        assert_eq!(fit((2000., 1000.), (1000., 800.)), (1000., 500.));
        assert_eq!(fit((100., 50.), (1000., 800.)), (100., 50.));
        assert_eq!(
            clamp_pan((900., 900.), (2000., 500.), (1000., 800.)),
            (500., 0.)
        );
    }
}
