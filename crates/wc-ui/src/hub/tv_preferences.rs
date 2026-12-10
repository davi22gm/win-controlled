//! O painel de preferências do Controle de TV: a velocidade da rolagem,
//! ajustada pelo próprio controle.

use gpui::{
    Context, Div, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, prelude::FluentBuilder as _, px, relative,
};
use wc_core::{
    hub::PadButton,
    pointer::{DEFAULT_SCROLL_SPEED, MAX_SCROLL_SPEED, MIN_SCROLL_SPEED, step_scroll_speed},
};

use super::{
    Hub,
    view::{HubView, hint},
};
use crate::{i18n::Strings, settings::Settings, theme::Palette};

impl Hub {
    pub(super) fn open_tv_preferences(&mut self, cx: &mut Context<Self>) {
        self.tv_preferences = true;
        cx.notify();
    }

    pub(super) fn close_tv_preferences(&mut self, cx: &mut Context<Self>) {
        self.tv_preferences = false;
        cx.notify();
    }

    /// Um passo mais rápido ou mais devagar.
    pub(super) fn nudge_scroll_speed(&mut self, faster: bool, cx: &mut Context<Self>) {
        let speed = step_scroll_speed(Settings::preferences(cx).scroll_speed, faster);
        Settings::set_scroll_speed(speed, cx);
        cx.notify();
    }

    /// Um botão com o painel aberto: X volta ao padrão e B fecha. Os lados são
    /// tratados como direção.
    pub(super) fn tv_preferences_button(&mut self, button: PadButton, cx: &mut Context<Self>) {
        match button {
            PadButton::X => {
                Settings::set_scroll_speed(DEFAULT_SCROLL_SPEED, cx);
                cx.notify();
            }
            PadButton::B => self.close_tv_preferences(cx),
            _ => {}
        }
    }
}

impl HubView {
    pub(super) fn tv_preferences(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &gpui::App,
    ) -> Div {
        let speed = Settings::preferences(cx)
            .scroll_speed
            .clamp(MIN_SCROLL_SPEED, MAX_SCROLL_SPEED);
        let step = |id: &'static str, label: &'static str, faster: bool| {
            let hub = self.hub.clone();
            let enabled = step_scroll_speed(speed, faster) != speed;
            div()
                .id(id)
                .size(px(32.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(9.))
                .border_2()
                .border_color(colors.border)
                .when(!enabled, |button| button.text_color(colors.text_muted))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    hub.update(cx, |hub, cx| hub.nudge_scroll_speed(faster, cx));
                })
                .child(label)
        };
        let bar = div()
            .flex_1()
            .h(px(8.))
            .rounded_full()
            .bg(colors.selected)
            .child(
                // O GPUI não recorta nos cantos: o preenchimento arredonda os seus.
                div()
                    .h_full()
                    .rounded_full()
                    .w(relative(f32::from(speed) / f32::from(MAX_SCROLL_SPEED)))
                    .bg(colors.accent),
            );
        let card = div()
            .w(px(520.))
            .max_w_full()
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .rounded(px(16.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.surface)
            .shadow_lg()
            .occlude()
            .child(
                div()
                    .px(px(10.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_size(px(16.))
                    .child(strings.hub_tv),
            )
            .child(
                div()
                    .p(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .rounded(px(10.))
                    .bg(colors.selected.opacity(0.5))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(strings.scroll_speed_title)
                            .child(format!("{speed}%")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(step("hub-scroll-slower", "−", false))
                            .child(bar)
                            .child(step("hub-scroll-faster", "+", true)),
                    ),
            )
            .child(
                div()
                    .px(px(10.))
                    .pt(px(4.))
                    .flex()
                    .gap(px(16.))
                    .text_size(px(12.))
                    .child(hint(&["←", "→"], strings.hub_tip_adjust, false, colors))
                    .child(hint(&["X"], strings.hub_hint_default, false, colors))
                    .child(hint(&["B"], strings.hub_hint_close, false, colors)),
            );
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .p(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::black().opacity(0.6))
            .occlude()
            .child(card)
    }
}
