//! O painel de atalhos do HUB: ver o que cada um faz e trocar as teclas pelo
//! controle.

use gpui::{
    Context, Div, InteractiveElement as _, ParentElement as _, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};
use wc_core::hub::{Binding, HubAction, PadButton};

use super::{
    Direction, Hub,
    view::{HubView, hint},
};
use crate::{i18n::Strings, settings::Settings, theme::Palette};

const KEY_COLUMN: f32 = 200.;

/// O nome de cada ação.
pub fn title(action: HubAction, strings: &'static Strings) -> &'static str {
    match action {
        HubAction::Hub => strings.shortcut_hub,
        HubAction::Keyboard => strings.shortcut_keyboard,
        HubAction::Cursor => strings.shortcut_cursor,
        HubAction::Grid => strings.shortcut_grid,
        HubAction::Mixer => strings.shortcut_mixer,
        HubAction::VolumeUp => strings.shortcut_volume_up,
        HubAction::VolumeDown => strings.shortcut_volume_down,
        HubAction::AppVolumeUp => strings.shortcut_app_volume_up,
        HubAction::AppVolumeDown => strings.shortcut_app_volume_down,
        HubAction::CloseApp => strings.shortcut_close_app,
        HubAction::SwitchApp => strings.shortcut_switch_app,
    }
}

pub struct Panel {
    /// A ação marcada e se é a coluna secundária.
    pub row: usize,
    pub secondary: bool,
    pub scroll: ScrollHandle,
}

impl Panel {
    fn marked(&self) -> (HubAction, bool) {
        let last = HubAction::ALL.len() - 1;
        (HubAction::ALL[self.row.min(last)], self.secondary)
    }

    pub(super) fn step(&mut self, direction: Direction) {
        let last = HubAction::ALL.len() - 1;
        match direction {
            Direction::Up => self.row = self.row.saturating_sub(1),
            Direction::Down => self.row = (self.row + 1).min(last),
            Direction::Left => self.secondary = false,
            Direction::Right => self.secondary = true,
        }
        self.scroll.scroll_to_item(self.row);
    }
}

impl Hub {
    pub(super) fn open_panel(&mut self, cx: &mut Context<Self>) {
        self.panel = Some(Panel {
            row: 0,
            secondary: false,
            scroll: ScrollHandle::new(),
        });
        cx.notify();
    }

    pub(super) fn close_panel(&mut self, cx: &mut Context<Self>) {
        self.panel = None;
        if self.recording.is_some() {
            self.record(None, cx);
        }
        cx.notify();
    }

    /// Um botão com o painel aberto: A grava, X limpa e B fecha.
    pub(super) fn panel_button(&mut self, button: PadButton, cx: &mut Context<Self>) {
        let Some(marked) = self.panel.as_ref().map(Panel::marked) else {
            return;
        };
        match button {
            PadButton::A => self.record(Some(marked), cx),
            PadButton::X => {
                Settings::set_shortcut(marked.0, marked.1, Binding::default(), cx);
                cx.notify();
            }
            PadButton::B => self.close_panel(cx),
            _ => {}
        }
    }

    /// Um clique do mouse numa das teclas.
    fn click_shortcut(&mut self, row: usize, secondary: bool, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.panel {
            panel.row = row;
            panel.secondary = secondary;
            let marked = panel.marked();
            self.record(Some(marked), cx);
        }
    }
}

impl HubView {
    pub(super) fn shortcuts(
        &self,
        panel: &Panel,
        recording: Option<(HubAction, bool)>,
        refused: bool,
        strings: &'static Strings,
        colors: Palette,
        cx: &gpui::App,
    ) -> Div {
        let shortcuts = Settings::preferences(cx).shortcuts.clone();
        let rows = HubAction::ALL.into_iter().enumerate().map(|(row, action)| {
            let slots = shortcuts.slots(action);
            let keys =
                [(false, &slots.primary), (true, &slots.secondary)].map(|(secondary, binding)| {
                    let marked = panel.row == row && panel.secondary == secondary;
                    let waiting = recording == Some((action, secondary));
                    let label = if waiting {
                        strings.shortcut_press.to_string()
                    } else if binding.is_empty() {
                        strings.shortcut_none.to_string()
                    } else {
                        binding.label()
                    };
                    let hub = self.hub.clone();
                    div()
                        .id(("hub-shortcut", row * 2 + usize::from(secondary)))
                        .w(px(KEY_COLUMN))
                        .h(px(32.))
                        .flex_none()
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .rounded(px(9.))
                        .border_2()
                        .border_color(if marked { colors.accent } else { colors.border })
                        .when(binding.is_empty() && !waiting, |key| {
                            key.text_color(colors.text_muted)
                        })
                        .when(waiting, |key| {
                            key.bg(colors.accent).text_color(colors.on_accent)
                        })
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            hub.update(cx, |hub, cx| hub.click_shortcut(row, secondary, cx));
                        })
                        .child(div().truncate().child(label))
                });
            div()
                .flex_none()
                .h(px(42.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(10.))
                .when(panel.row == row, |line| line.bg(colors.selected))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(title(action, strings)),
                )
                .children(keys)
        });
        let heading = |label: &'static str| {
            div()
                .w(px(KEY_COLUMN))
                .flex_none()
                .text_size(px(11.5))
                .text_color(colors.text_muted)
                .child(label)
        };
        let message = if recording.is_some() {
            Some((colors.accent, strings.hub_shortcut_waiting))
        } else {
            refused.then_some((colors.warning, strings.hub_shortcut_refused))
        };
        let card = div()
            .w(px(760.))
            .max_w_full()
            .max_h_full()
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(16.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.surface)
            .shadow_lg()
            .occlude()
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(10.))
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(16.))
                            .child(strings.nav_shortcuts),
                    )
                    .child(heading(strings.shortcut_primary))
                    .child(heading(strings.shortcut_secondary)),
            )
            .child(
                div()
                    .id("hub-shortcuts")
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&panel.scroll)
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .children(rows),
            )
            .children(message.map(|(color, text)| div().px(px(10.)).text_color(color).child(text)))
            .child(
                div()
                    .px(px(10.))
                    .pt(px(4.))
                    .flex()
                    .gap(px(16.))
                    .text_size(px(12.))
                    .child(hint(&["A"], strings.hub_shortcut_change, false, colors))
                    .child(hint(&["X"], strings.shortcut_clear, false, colors))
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
