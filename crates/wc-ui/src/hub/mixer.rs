//! O mixer à direita do HUB: o volume geral e o dos programas com som.

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderImage, ScrollHandle, StatefulInteractiveElement as _, Styled as _, Task, div, img,
    prelude::FluentBuilder as _, px,
};
use image::{Frame, RgbaImage};
use wc_core::mixer::{Channel, stepped, visible};

use super::{Hub, view::HubView};
use crate::{components::slider, i18n::Strings, theme::Palette};

pub const WIDTH: f32 = 320.;
const REFRESH: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Mixer {
    pub channels: Vec<Channel>,
    icons: HashMap<String, Arc<RenderImage>>,
    pub scroll: ScrollHandle,
    /// O canal cujo controle o mouse arrasta.
    dragging: Option<String>,
    /// Descartada ao fechar o HUB.
    reading: Option<Task<()>>,
}

impl Mixer {
    pub fn clear(&mut self, cx: &mut Context<Hub>) {
        self.reading = None;
        self.dragging = None;
        self.channels.clear();
        for (_, icon) in self.icons.drain() {
            cx.drop_image(icon, None);
        }
    }
}

impl Hub {
    /// Mantém o mixer em dia enquanto o HUB está aberto.
    pub(super) fn watch_audio(&mut self, cx: &mut Context<Self>) {
        let source = Arc::clone(&self.audio);
        self.mixer.reading = Some(cx.spawn(async move |this, cx| {
            loop {
                let listing = Arc::clone(&source);
                let channels = cx.background_spawn(async move { listing.list() }).await;
                let Ok(missing) = this.update(cx, |this, cx| this.show_channels(channels, cx))
                else {
                    break;
                };
                for key in missing {
                    let (reading, wanted) = (Arc::clone(&source), key.clone());
                    let icon = cx
                        .background_spawn(async move { reading.icon(&wanted) })
                        .await
                        .and_then(|icon| {
                            // O GPUI espera BGRA, a mesma ordem do Windows.
                            let pixels = RgbaImage::from_raw(icon.width, icon.height, icon.pixels)?;
                            Some(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
                        });
                    let stored = this.update(cx, |this, cx| {
                        if let Some(icon) = icon {
                            this.mixer.icons.insert(key, icon);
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

    /// Atualiza os volumes e devolve os programas ainda sem ícone.
    fn show_channels(&mut self, channels: Vec<Channel>, cx: &mut Context<Self>) -> Vec<String> {
        // Arrastando, a leitura não desfaz o que está sendo ajustado.
        if self.mixer.dragging.is_none() {
            let shown = visible(channels, &self.mixer.channels);
            if shown != self.mixer.channels {
                self.mixer.channels = shown;
                if let Some(at) = self.level {
                    let last = self.mixer.channels.len().checked_sub(1);
                    self.level = last.map(|last| at.min(last));
                }
                cx.notify();
            }
        }
        self.mixer
            .channels
            .iter()
            .filter(|channel| {
                !channel.key.is_empty() && !self.mixer.icons.contains_key(&channel.key)
            })
            .map(|channel| channel.key.clone())
            .collect()
    }

    pub(super) fn set_volume(&mut self, at: usize, volume: u8, cx: &mut Context<Self>) {
        if let Some(channel) = self.mixer.channels.get_mut(at)
            && (channel.volume != volume || channel.muted)
        {
            channel.volume = volume;
            channel.muted = false;
            self.audio.set_volume(&channel.key, volume);
            cx.notify();
        }
    }

    /// Um passo do controle no canal marcado.
    pub(super) fn nudge_volume(&mut self, up: bool, cx: &mut Context<Self>) {
        let marked = self
            .level
            .and_then(|at| Some((at, self.mixer.channels.get(at)?.volume)));
        if let Some((at, volume)) = marked {
            self.set_volume(at, stepped(volume, up), cx);
        }
    }
}

impl HubView {
    pub(super) fn mixer(
        &self,
        mixer: &Mixer,
        marked: Option<usize>,
        // O canal marcado está sendo ajustado.
        editing: bool,
        strings: &'static Strings,
        colors: Palette,
    ) -> impl IntoElement + use<> {
        let channels =
            mixer.channels.iter().enumerate().map(|(at, channel)| {
                let name = if channel.key.is_empty() {
                    strings.hub_master_volume.to_string()
                } else {
                    channel.name.clone()
                };
                let icon = match mixer.icons.get(&channel.key) {
                    Some(icon) => div().child(img(Arc::clone(icon)).size(px(22.))),
                    // O geral, e quem não tem ícone, mostram a inicial.
                    None => div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .bg(colors.selected)
                        .text_size(px(12.))
                        .child(if channel.key.is_empty() {
                            "♪".to_string()
                        } else {
                            name.chars()
                                .next()
                                .map(|first| first.to_uppercase().to_string())
                                .unwrap_or_default()
                        }),
                };
                let (change, release) = (self.hub.clone(), self.hub.clone());
                let key = channel.key.clone();
                let bar = slider(
                    channel.volume,
                    mixer.dragging.as_ref() == Some(&channel.key),
                    colors,
                    move |volume, _, cx| {
                        change.update(cx, |hub, cx| {
                            hub.mixer.dragging = Some(key.clone());
                            hub.set_volume(at, volume, cx);
                        });
                    },
                    move |_, cx| {
                        release.update(cx, |hub, cx| {
                            if hub.mixer.dragging.take().is_some() {
                                cx.notify();
                            }
                        });
                    },
                );
                div()
                    .id(("channel", at))
                    .flex_none()
                    .px(px(12.))
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .rounded(px(12.))
                    .border_3()
                    .border_color(if marked == Some(at) {
                        colors.accent
                    } else {
                        colors.border
                    })
                    .bg(colors.raised)
                    .when(editing && marked == Some(at), |card| {
                        card.bg(colors.accent.opacity(0.22))
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(icon.size(px(22.)).flex_none())
                            .child(div().flex_1().min_w_0().truncate().child(name))
                            .child(div().text_color(colors.text_secondary).child(
                                if channel.muted {
                                    strings.hub_muted.to_string()
                                } else {
                                    format!("{}%", channel.volume)
                                },
                            )),
                    )
                    .child(div().flex().child(bar))
            });
        div()
            .id("hub-mixer")
            .w(px(WIDTH))
            .h_full()
            .flex_none()
            .overflow_y_scroll()
            .track_scroll(&mixer.scroll)
            .pr(px(20.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(channels)
            .when(mixer.channels.is_empty(), |list| {
                list.child(
                    div()
                        .text_color(colors.text_muted)
                        .child(strings.hub_no_audio),
                )
            })
    }
}
