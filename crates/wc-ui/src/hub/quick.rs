//! Os atalhos que agem sem abrir o HUB: volumes, fechar e alternar programas. O
//! retorno é um cartão pequeno por cima de tudo, que some sozinho.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, RenderImage,
    Styled as _, Subscription, Task, Window, WindowHandle, div, img, prelude::FluentBuilder as _,
    px, relative,
};
use image::{Frame, RgbaImage};
use wc_core::{
    hub::{HubAction, Screen},
    mixer::stepped,
};

use super::{Hub, overlay_options};
use crate::{
    settings::Settings,
    shell::{FONT_FAMILY, native_window},
};

const CARD: (f32, f32) = (340., 116.);
/// Distância do alto da tela.
const TOP: f32 = 48.;
/// Quanto o cartão fica depois da última mudança.
const LINGER: Duration = Duration::from_millis(1600);
/// Segurar o atalho de volume espera isto e então repete.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);
/// Dentro deste tempo, fechar de novo finaliza o programa.
const SECOND_PRESS: Duration = Duration::from_secs(2);
/// O Explorer também é a área de trabalho e a barra de tarefas.
const SHELL: &str = "explorer";

/// O que o cartão mostra.
#[derive(Clone)]
pub struct Card {
    pub title: String,
    /// O volume, de 0 a 100; sem ele, só a mensagem.
    pub volume: Option<u8>,
    pub message: Option<&'static str>,
    pub icon: Option<Arc<RenderImage>>,
}

#[derive(Default)]
pub struct Quick {
    pub card: Option<Card>,
    /// A janela do cartão; criada fora das alterações do HUB.
    window: Option<WindowHandle<CardView>>,
    hiding: Option<Task<()>>,
    /// O atalho de volume sendo segurado.
    repeating: Option<(HubAction, Task<()>)>,
    /// A última janela pedida para fechar, e quando.
    closing: Option<(isize, Instant)>,
}

pub const fn is_volume(action: HubAction) -> bool {
    matches!(
        action,
        HubAction::VolumeUp
            | HubAction::VolumeDown
            | HubAction::AppVolumeUp
            | HubAction::AppVolumeDown
    )
}

impl Hub {
    /// Um passo de volume agora e, segurando o atalho, mais passos.
    pub(super) fn hold_volume(&mut self, action: HubAction, cx: &mut Context<Self>) {
        if self
            .quick
            .repeating
            .as_ref()
            .is_some_and(|(held, _)| *held == action)
        {
            return;
        }
        self.change_volume(action, cx);
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REPEAT_AFTER).await;
            while this
                .update(cx, |this, cx| this.change_volume(action, cx))
                .is_ok()
            {
                cx.background_executor().timer(REPEAT_EVERY).await;
            }
        });
        self.quick.repeating = Some((action, task));
    }

    pub(super) fn release_volume(&mut self) {
        self.quick.repeating = None;
    }

    fn change_volume(&mut self, action: HubAction, cx: &mut Context<Self>) {
        let strings = Settings::strings(cx);
        let up = matches!(action, HubAction::VolumeUp | HubAction::AppVolumeUp);
        let of_app = matches!(action, HubAction::AppVolumeUp | HubAction::AppVolumeDown);
        // O aviso de que o geral está sendo mudado no lugar do programa.
        let mut fallback = None;
        let key = match of_app.then(|| self.windows.foreground()) {
            None => String::new(),
            Some(Some(window)) => window.app,
            Some(None) if Settings::preferences(cx).app_volume_falls_back => {
                fallback = Some(strings.quick_fallback);
                String::new()
            }
            Some(None) => {
                self.show_message(String::new(), strings.quick_no_app, cx);
                return;
            }
        };
        let channels = self.audio.list();
        let Some(channel) = channels
            .iter()
            .find(|channel| channel.key.eq_ignore_ascii_case(&key))
        else {
            self.show_message(key, strings.quick_no_audio, cx);
            return;
        };
        let volume = stepped(channel.volume, up);
        self.audio.set_volume(&channel.key, volume);
        let title = if channel.key.is_empty() {
            strings.hub_master_volume.to_string()
        } else {
            channel.name.clone()
        };
        // O ícone já mostrado é reaproveitado.
        let icon = self
            .quick
            .card
            .as_ref()
            .filter(|card| card.title == title)
            .and_then(|card| card.icon.clone())
            .or_else(|| {
                let icon = (!channel.key.is_empty())
                    .then(|| self.audio.icon(&channel.key))
                    .flatten()?;
                let pixels = RgbaImage::from_raw(icon.width, icon.height, icon.pixels)?;
                Some(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
            });
        self.show_card(
            Card {
                title,
                volume: Some(volume),
                message: fallback,
                icon,
            },
            cx,
        );
    }

    /// Pede à janela em foco que feche; de novo em seguida, finaliza o programa
    /// dela.
    pub(super) fn close_app(&mut self, cx: &mut Context<Self>) {
        let strings = Settings::strings(cx);
        let pressed_again = self
            .quick
            .closing
            .take()
            .filter(|(id, at)| at.elapsed() < SECOND_PRESS && self.windows.exists(*id));
        if let Some((id, _)) = pressed_again {
            let app = self.windows.program(id).unwrap_or_default();
            if app.eq_ignore_ascii_case(SHELL) {
                self.windows.close(id);
                self.show_message(app, strings.quick_closing, cx);
            } else {
                self.windows.kill(id);
                self.show_message(app, strings.quick_killed, cx);
            }
            return;
        }
        match self.windows.foreground() {
            Some(window) => {
                self.windows.close(window.id);
                self.quick.closing = Some((window.id, Instant::now()));
                self.show_message(window.app, strings.quick_closing, cx);
            }
            None => self.show_message(String::new(), strings.quick_no_app, cx),
        }
    }

    /// Volta ao programa que estava em foco antes do atual.
    pub(super) fn switch_app(&mut self, cx: &mut Context<Self>) {
        match self.windows.previous() {
            Some(id) => {
                if self.open {
                    self.leaving = Some(id);
                    self.close(cx);
                } else {
                    self.windows.activate(id);
                }
            }
            None => {
                let message = Settings::strings(cx).quick_no_previous;
                self.show_message(String::new(), message, cx);
            }
        }
    }

    fn show_message(&mut self, title: String, message: &'static str, cx: &mut Context<Self>) {
        self.show_card(
            Card {
                title,
                volume: None,
                message: Some(message),
                icon: None,
            },
            cx,
        );
    }

    fn show_card(&mut self, card: Card, cx: &mut Context<Self>) {
        self.quick.card = Some(card);
        self.quick.hiding = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LINGER).await;
            // A falha só ocorre se o HUB já foi destruído.
            let _ = this.update(cx, |this, cx| {
                this.quick.card = None;
                this.sync_card(cx);
            });
        }));
        self.sync_card(cx);
    }

    /// Abre, redesenha ou fecha a janela do cartão.
    fn sync_card(&mut self, cx: &mut Context<Self>) {
        let hub = cx.entity();
        // Uma janela é desenhada ao abrir, e o desenho lê o HUB.
        cx.defer(move |cx| sync_card_window(&hub, cx));
        cx.notify();
    }
}

fn sync_card_window(hub: &Entity<Hub>, cx: &mut App) {
    let state = hub.read(cx);
    let (wanted, window) = (state.quick.card.is_some(), state.quick.window);
    let system = std::rc::Rc::clone(&state.system);
    match (wanted, window) {
        (true, None) => {
            let screen = system.screen();
            let scaled = |value: f32| (value * screen.scale) as i32;
            let area = Screen {
                x: screen.x + (screen.width - scaled(CARD.0)) / 2,
                y: screen.y + scaled(TOP),
                width: scaled(CARD.0),
                height: scaled(CARD.1),
                scale: screen.scale,
            };
            let view = hub.clone();
            let opened = cx.open_window(overlay_options(area), |_, cx| {
                cx.new(|cx| CardView {
                    _hub: cx.observe(&view, |_, _, cx| cx.notify()),
                    hub: view,
                })
            });
            match opened {
                Ok(window) => {
                    if let Ok(Some(id)) = window.update(cx, |_, window, _| native_window(window)) {
                        // O mouse passa por ele: não atrapalha o jogo.
                        system.overlay(id, area, true);
                    }
                    hub.update(cx, |hub, _| hub.quick.window = Some(window));
                }
                Err(error) => wc_core::log!("não foi possível mostrar o volume: {error}"),
            }
        }
        (false, Some(window)) => {
            // Falha apenas se a janela já foi fechada.
            let _ = window.update(cx, |_, window, _| window.remove_window());
            hub.update(cx, |hub, _| hub.quick.window = None);
        }
        _ => {}
    }
}

struct CardView {
    hub: Entity<Hub>,
    _hub: Subscription,
}

impl Render for CardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Settings::palette(window.appearance(), cx);
        let card = self.hub.read(cx).quick.card.clone();
        div().size_full().p(px(6.)).children(card.map(|card| {
            div()
                .size_full()
                .px(px(16.))
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(10.))
                .rounded(px(14.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.surface)
                .text_color(colors.text)
                .text_size(px(14.))
                .font_family(FONT_FAMILY)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .children(card.icon.map(|icon| img(icon).size(px(24.))))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(card.title),
                        )
                        .children(card.volume.map(|volume| div().child(format!("{volume}%")))),
                )
                .when_some(card.volume, |card, volume| {
                    card.child(
                        div()
                            .h(px(8.))
                            .rounded_full()
                            .overflow_hidden()
                            .bg(colors.selected)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(f32::from(volume) / 100.))
                                    .bg(colors.accent),
                            ),
                    )
                })
                .when_some(card.message, |card, message| {
                    card.child(
                        div()
                            .text_size(px(12.))
                            .text_color(colors.text_secondary)
                            .child(message),
                    )
                })
        }))
    }
}
