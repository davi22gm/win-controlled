//! Um aviso discreto de que a Xbox Game Bar abre pelo controle. É opcional
//! desativá-la, e quem desconsidera não o vê mais; o interruptor continua em
//! Configurações › Atalhos.

use gpui::{Context, Div, ParentElement as _, Styled as _, div, px};

use super::Shell;
use crate::{
    assets::IconName,
    components::{ButtonStyle, button, icon},
    hub::Hub,
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

impl Shell {
    fn disable_game_bar(&mut self, cx: &mut Context<Self>) {
        let Some(hub) = Hub::global(cx) else {
            return;
        };
        if let Err(error) = hub.read(cx).system().set_game_bar_button(false) {
            wc_core::log!("não foi possível desativar a Game Bar no controle: {error}");
        }
        // Se falhou, o aviso continua: a leitura diz que ela segue ligada.
        self.settings_page.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    pub(super) fn render_game_bar_notice(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if Settings::preferences(cx).hide_game_bar_notice
            || !Hub::global(cx)?.read(cx).system().game_bar_on_controller()
        {
            return None;
        }
        let disable = button(
            "game-bar-disable",
            strings.game_bar_disable,
            ButtonStyle::Secondary,
            true,
            colors,
            cx.listener(|this, _, _, cx| this.disable_game_bar(cx)),
        );
        let ignore = button(
            "game-bar-ignore",
            strings.game_bar_ignore,
            ButtonStyle::Secondary,
            true,
            colors,
            cx.listener(|_, _, _, cx| {
                Settings::hide_game_bar_notice(cx);
                cx.notify();
            }),
        );
        let banner = div()
            .mx(px(8.))
            .mb(px(8.))
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .px(px(14.))
            .py(px(6.))
            .rounded(px(10.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.surface)
            .child(icon(IconName::Controller, 16., colors.text_muted).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w(px(240.))
                    .text_size(px(12.5))
                    .text_color(colors.text_secondary)
                    .child(strings.game_bar_notice),
            )
            .child(disable)
            .child(ignore);
        Some(banner)
    }
}
