//! A grade das janelas abertas no HUB, como no Alt+Tab.

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui::{
    AppContext as _, Context, Div, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, RenderImage, ScrollHandle, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Task, div, img, prelude::FluentBuilder as _, px,
};
use image::{Frame, RgbaImage};
use wc_core::windows::{CARD_GAP, CARD_WIDTH, MARGIN, OpenWindow, Thumbnail};

use super::{Hub, view::HubView};
use crate::{i18n::Strings, theme::Palette};

const PICTURE_HEIGHT: f32 = 160.;
/// De quanto em quanto a lista é relida com o HUB aberto.
const REFRESH: Duration = Duration::from_millis(1500);

/// As janelas mostradas, as miniaturas e a rolagem da grade.
#[derive(Default)]
pub struct Grid {
    pub windows: Vec<OpenWindow>,
    /// A janela em primeiro plano, ou a que o HUB tirou de lá ao abrir.
    focused: Option<isize>,
    pictures: HashMap<isize, Arc<RenderImage>>,
    pub columns: usize,
    pub scroll: ScrollHandle,
    /// Descartada ao fechar o HUB.
    reading: Option<Task<()>>,
}

impl Grid {
    /// Esquece tudo e libera as imagens.
    pub fn clear(&mut self, cx: &mut Context<Hub>) {
        self.reading = None;
        self.windows.clear();
        self.focused = None;
        for (_, picture) in self.pictures.drain() {
            cx.drop_image(picture, None);
        }
    }
}

fn render_image(thumbnail: Thumbnail) -> Option<Arc<RenderImage>> {
    // O GPUI espera BGRA, a mesma ordem que o Windows entrega.
    let pixels = RgbaImage::from_raw(thumbnail.width, thumbnail.height, thumbnail.pixels)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}

impl Hub {
    /// Mantém a grade em dia enquanto o HUB está aberto.
    pub(super) fn watch_windows(&mut self, cx: &mut Context<Self>) {
        let source = Arc::clone(&self.windows);
        // O dobro do tamanho do cartão, para telas com escala.
        let (width, height) = ((CARD_WIDTH * 2.) as u32, (PICTURE_HEIGHT * 2.) as u32);
        self.grid.reading = Some(cx.spawn(async move |this, cx| {
            loop {
                let listing = Arc::clone(&source);
                let windows = cx.background_spawn(async move { listing.list() }).await;
                let Ok(missing) = this.update(cx, |this, cx| this.show_windows(windows, cx)) else {
                    break;
                };
                for id in missing {
                    let drawing = Arc::clone(&source);
                    let picture = cx
                        .background_spawn(async move { drawing.thumbnail(id, width, height) })
                        .await
                        .and_then(render_image);
                    let stored = this.update(cx, |this, cx| {
                        if let Some(picture) = picture {
                            this.grid.pictures.insert(id, picture);
                            cx.notify();
                        }
                    });
                    if stored.is_err() {
                        return;
                    }
                }
                cx.background_executor().timer(REFRESH).await;
            }
        }));
    }

    /// Atualiza a lista e devolve as janelas que ainda não têm miniatura.
    fn show_windows(&mut self, windows: Vec<OpenWindow>, cx: &mut Context<Self>) -> Vec<isize> {
        // A seleção acompanha a janela, mesmo que ela mude de lugar.
        let chosen = self
            .tile
            .and_then(|at| self.grid.windows.get(at))
            .map(|window| window.id);
        let focused = self.windows.foreground().map(|window| window.id);
        if self.grid.focused != focused {
            self.grid.focused = focused;
            cx.notify();
        }
        if self.grid.windows != windows {
            let gone: Vec<isize> = self
                .grid
                .pictures
                .keys()
                .copied()
                .filter(|id| windows.iter().all(|window| window.id != *id))
                .collect();
            for id in gone {
                if let Some(picture) = self.grid.pictures.remove(&id) {
                    cx.drop_image(picture, None);
                }
            }
            if let Some(at) = self.tile {
                let moved = windows.iter().position(|window| Some(window.id) == chosen);
                self.tile = match moved {
                    Some(found) => Some(found),
                    None => windows.len().checked_sub(1).map(|last| at.min(last)),
                };
                if self.tile.is_none() && self.keyboard.is_none() {
                    self.option = Some(0);
                }
            }
            // O popup de uma janela que fechou não tem mais sentido.
            let open = |id| windows.iter().any(|window| window.id == id);
            if self.menu.as_ref().is_some_and(|menu| !open(menu.window)) {
                self.menu = None;
            }
            self.grid.windows = windows;
            cx.notify();
        }
        self.grid
            .windows
            .iter()
            .filter(|window| !window.minimized && !self.grid.pictures.contains_key(&window.id))
            .map(|window| window.id)
            .collect()
    }

    /// Traz a janela para a frente e fecha o HUB, como o Alt+Tab.
    pub(super) fn switch_to(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(window) = self.grid.windows.get(at) {
            self.leaving = Some(window.id);
            self.close(cx);
        }
    }
}

impl HubView {
    pub(super) fn grid(
        &self,
        grid: &Grid,
        chosen: Option<usize>,
        strings: &'static Strings,
        colors: Palette,
    ) -> impl IntoElement + use<> {
        let columns = grid.columns.max(1);
        let rows = grid
            .windows
            .chunks(columns)
            .enumerate()
            .map(|(row, windows)| {
                let cards = windows.iter().enumerate().map(|(column, window)| {
                    let at = row * columns + column;
                    self.card(grid, window, at, chosen == Some(at), strings, colors)
                });
                div().flex().flex_none().gap(px(CARD_GAP)).children(cards)
            });
        div()
            .id("hub-windows")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&grid.scroll)
            .px(px(MARGIN))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(CARD_GAP))
            .children(rows)
            .when(grid.windows.is_empty(), |list| {
                list.child(
                    div()
                        .text_color(colors.text_muted)
                        .child(strings.hub_no_windows),
                )
            })
    }

    fn card(
        &self,
        grid: &Grid,
        window: &OpenWindow,
        at: usize,
        chosen: bool,
        strings: &'static Strings,
        colors: Palette,
    ) -> impl IntoElement + use<> {
        let hub = self.hub.clone();
        let picture: Div = div()
            .h(px(PICTURE_HEIGHT))
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(px(8.))
            .bg(colors.background)
            .map(|frame| match grid.pictures.get(&window.id) {
                Some(picture) => frame.child(
                    img(Arc::clone(picture))
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                ),
                // Sem imagem, a inicial do programa.
                None => frame.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(4.))
                        .text_color(colors.text_muted)
                        .child(
                            div().text_size(px(40.)).child(
                                window
                                    .app
                                    .chars()
                                    .next()
                                    .map(|first| first.to_uppercase().to_string())
                                    .unwrap_or_default(),
                            ),
                        )
                        .when(window.minimized, |empty| {
                            empty.child(div().text_size(px(12.)).child(strings.hub_minimized))
                        }),
                ),
            });
        let focused = grid.focused == Some(window.id);
        let badge = focused.then(|| {
            div()
                .absolute()
                .top(px(14.))
                .left(px(14.))
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(8.))
                .py(px(2.))
                .rounded_full()
                .bg(colors.success)
                .text_color(gpui::white())
                .text_size(px(11.))
                .font_weight(gpui::FontWeight::BOLD)
                .child(div().size(px(6.)).rounded_full().bg(gpui::white()))
                .child(strings.hub_focused)
        });
        div()
            .id(("hub-window", at))
            .relative()
            .w(px(CARD_WIDTH))
            .flex_none()
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .rounded(px(14.))
            .border_3()
            .border_color(if chosen {
                colors.accent
            } else if focused {
                colors.success
            } else {
                colors.border
            })
            .bg(if chosen {
                colors.selected
            } else {
                colors.raised
            })
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                // Fora do desenho: trocar de janela fecha esta.
                let hub = hub.clone();
                cx.defer(move |cx| hub.update(cx, |hub, cx| hub.switch_to(at, cx)));
            })
            .child(picture)
            .child(div().truncate().child(window.title.clone()))
            .child(
                div()
                    .truncate()
                    .text_size(px(11.5))
                    .text_color(colors.text_muted)
                    .child(window.app.clone()),
            )
            // Por último, por cima da miniatura.
            .children(badge)
    }
}
