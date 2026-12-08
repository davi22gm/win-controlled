//! Página Prints de Tela: as imagens da pasta dos prints.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _,
    Render, RenderImage, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Task,
    Window, div, img, prelude::FluentBuilder as _, px,
};
use image::{Frame, imageops::thumbnail};
use wc_core::screenshot::{self, ScreenCapture};

use super::scaffold;
use crate::{
    components::{ButtonStyle, ScrollbarState, button, scroll_area},
    settings::Settings,
};

const CARD_WIDTH: f32 = 260.;
const PICTURE_HEIGHT: f32 = 150.;
/// Quantos prints, dos mais novos, a página mostra.
const SHOWN: usize = 100;

/// A pasta dos prints: a escolhida ou a padrão.
pub fn folder(screen: &dyn ScreenCapture, cx: &gpui::App) -> Option<PathBuf> {
    Settings::preferences(cx)
        .screenshots_dir
        .clone()
        .or_else(|| screen.default_folder())
}

/// Uma miniatura em BGRA, como o GPUI espera.
fn load(path: &Path) -> Option<Arc<RenderImage>> {
    let full = image::open(path)
        .inspect_err(|error| wc_core::log!("print ilegível: {error}"))
        .ok()?
        .into_rgba8();
    let scale = (CARD_WIDTH * 2. / full.width() as f32)
        .min(PICTURE_HEIGHT * 2. / full.height() as f32)
        .min(1.);
    let size = |value: u32| ((value as f32 * scale) as u32).max(1);
    let mut small = thumbnail(&full, size(full.width()), size(full.height()));
    for pixel in small.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![Frame::new(small)])))
}

pub struct ScreenshotsPage {
    screen: Arc<dyn ScreenCapture>,
    files: Vec<PathBuf>,
    pictures: HashMap<PathBuf, Arc<RenderImage>>,
    /// A pasta não pôde ser lida.
    failed: bool,
    scroll: ScrollbarState,
    /// A leitura em andamento; uma nova cancela a anterior.
    reading: Option<Task<()>>,
}

impl ScreenshotsPage {
    pub fn new(screen: Arc<dyn ScreenCapture>) -> Self {
        Self {
            screen,
            files: Vec::new(),
            pictures: HashMap::new(),
            failed: false,
            scroll: ScrollbarState::default(),
            reading: None,
        }
    }

    /// Relê a pasta e carrega as miniaturas que faltam.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = folder(self.screen.as_ref(), cx) else {
            self.failed = true;
            cx.notify();
            return;
        };
        self.reading = Some(cx.spawn(async move |this, cx| {
            let listed = cx
                .background_spawn(async move { screenshot::list(&folder) })
                .await;
            let Ok(missing) = this.update(cx, |this, cx| {
                this.failed = listed.is_err();
                this.files = listed.unwrap_or_else(|error| {
                    wc_core::log!("não foi possível ler os prints: {error}");
                    Vec::new()
                });
                this.files.truncate(SHOWN);
                let gone: Vec<PathBuf> = this
                    .pictures
                    .keys()
                    .filter(|path| !this.files.contains(path))
                    .cloned()
                    .collect();
                for path in gone {
                    if let Some(picture) = this.pictures.remove(&path) {
                        cx.drop_image(picture, None);
                    }
                }
                cx.notify();
                this.files
                    .iter()
                    .filter(|path| !this.pictures.contains_key(*path))
                    .cloned()
                    .collect::<Vec<_>>()
            }) else {
                return;
            };
            for path in missing {
                let reading = path.clone();
                let picture = cx.background_spawn(async move { load(&reading) }).await;
                let stored = this.update(cx, |this, cx| {
                    if let Some(picture) = picture {
                        this.pictures.insert(path, picture);
                        cx.notify();
                    }
                });
                if stored.is_err() {
                    break;
                }
            }
        }));
    }

    /// Abre a pasta no Explorer, criando-a se ainda não existe.
    fn open_folder(&self, cx: &mut Context<Self>) {
        let Some(folder) = folder(self.screen.as_ref(), cx) else {
            return;
        };
        match std::fs::create_dir_all(&folder) {
            Ok(()) => cx.open_with_system(&folder),
            Err(error) => wc_core::log!("não foi possível abrir a pasta dos prints: {error}"),
        }
    }
}

impl Render for ScreenshotsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Settings::palette(window.appearance(), cx);
        let strings = Settings::strings(cx);
        let path = folder(self.screen.as_ref(), cx)
            .map(|folder| folder.to_string_lossy().into_owned())
            .unwrap_or_default();

        let toolbar = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(colors.text_muted)
                    .child(path),
            )
            .child(button(
                "shots-refresh",
                strings.shots_refresh,
                ButtonStyle::Secondary,
                true,
                colors,
                cx.listener(|this, _, _, cx| this.refresh(cx)),
            ))
            .child(button(
                "shots-folder",
                strings.shots_open_folder,
                ButtonStyle::Primary,
                true,
                colors,
                cx.listener(|this, _, _, cx| this.open_folder(cx)),
            ));

        let cards = self.files.iter().enumerate().map(|(index, file)| {
            let opened = file.clone();
            let name = file
                .file_stem()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            div()
                .id(("shot", index))
                .w(px(CARD_WIDTH))
                .flex_none()
                .p(px(8.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .rounded(px(12.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.raised)
                .cursor_pointer()
                .hover(|style| style.border_color(colors.accent))
                .on_click(cx.listener(move |_, _, _, cx| cx.open_with_system(&opened)))
                .child(
                    div()
                        .h(px(PICTURE_HEIGHT))
                        .rounded(px(8.))
                        .overflow_hidden()
                        .bg(colors.background)
                        .when_some(self.pictures.get(file), |frame, picture| {
                            frame.child(
                                img(Arc::clone(picture))
                                    .size_full()
                                    .object_fit(ObjectFit::Contain),
                            )
                        }),
                )
                .child(div().truncate().text_size(px(12.)).child(name))
        });
        let message = if self.failed {
            Some(strings.shots_error)
        } else {
            self.files.is_empty().then_some(strings.shots_empty)
        };
        let gallery = div()
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .pr(px(10.))
            .children(cards)
            .when_some(message, |gallery, message| {
                gallery.child(div().text_color(colors.text_muted).child(message))
            });

        scaffold(
            strings.nav_screenshots,
            strings.screenshots_subtitle,
            colors,
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(toolbar)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .child(scroll_area("shots-scroll", &self.scroll, colors, gallery)),
                ),
        )
    }
}
