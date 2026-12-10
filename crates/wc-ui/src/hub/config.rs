//! O painel de configurações do HUB: as opções da seção Hub, ajustadas pelo
//! próprio controle. A pasta dos prints fica só no app, que sabe escolher uma.

use gpui::{
    Context, Div, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, prelude::FluentBuilder as _, px,
};
use wc_core::{
    hub::PadButton,
    pointer::{MAX_SCROLL_SPEED, MIN_SCROLL_SPEED, step_scroll_speed},
    windows::MAX_COLUMNS,
};

use super::{
    Direction, Hub,
    view::{HubView, hint},
};
use crate::{components::switch, i18n::Strings, settings::Settings, theme::Palette};

/// Quantas opções o painel tem.
pub(super) const ITEMS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    Columns,
    ScrollSpeed,
    Recents,
    ClearRecents,
    VolumeFallback,
}

impl Item {
    const ALL: [Self; ITEMS] = [
        Self::Columns,
        Self::ScrollSpeed,
        Self::Recents,
        Self::ClearRecents,
        Self::VolumeFallback,
    ];

    const fn title(self, strings: &'static Strings) -> &'static str {
        match self {
            Self::Columns => strings.hub_columns_title,
            Self::ScrollSpeed => strings.scroll_speed_title,
            Self::Recents => strings.recents_title,
            Self::ClearRecents => strings.hub_clear_recents,
            Self::VolumeFallback => strings.fallback_title,
        }
    }

    const fn body(self, strings: &'static Strings) -> &'static str {
        match self {
            Self::Columns => strings.hub_columns_body,
            Self::ScrollSpeed => strings.scroll_speed_body,
            Self::Recents | Self::ClearRecents => strings.recents_body,
            Self::VolumeFallback => strings.fallback_body,
        }
    }
}

/// A linha marcada depois de um passo para cima ou para baixo.
fn walk(row: usize, down: bool) -> usize {
    if down {
        (row + 1).min(Item::ALL.len() - 1)
    } else {
        row.saturating_sub(1)
    }
}

impl Hub {
    pub(super) fn open_config(&mut self, cx: &mut Context<Self>) {
        self.config = Some(0);
        // Ao reabrir, os interruptores não repetem o movimento.
        self.config_flips = [0; ITEMS];
        cx.notify();
    }

    pub(super) fn close_config(&mut self, cx: &mut Context<Self>) {
        self.config = None;
        cx.notify();
    }

    /// Cima e baixo escolhem a opção; os lados a mudam.
    pub(super) fn config_move(&mut self, direction: Direction, cx: &mut Context<Self>) {
        let Some(row) = self.config else {
            return;
        };
        match direction {
            Direction::Up | Direction::Down => {
                self.config = Some(walk(row, direction == Direction::Down));
            }
            Direction::Left | Direction::Right => {
                self.change_config(Item::ALL[row], direction == Direction::Right, cx);
            }
        }
        cx.notify();
    }

    /// Um botão com o painel aberto: A liga, desliga ou limpa, e B fecha.
    pub(super) fn config_button(&mut self, button: PadButton, cx: &mut Context<Self>) {
        match button {
            PadButton::A => {
                if let Some(row) = self.config {
                    self.activate_config(Item::ALL[row], cx);
                }
            }
            PadButton::B => self.close_config(cx),
            _ => {}
        }
    }

    fn activate_config(&mut self, item: Item, cx: &mut Context<Self>) {
        let preferences = Settings::preferences(cx);
        match item {
            Item::Columns | Item::ScrollSpeed => {}
            Item::Recents => {
                let on = !preferences.recent_suggestions;
                self.change_config(item, on, cx);
            }
            Item::ClearRecents => Settings::clear_recents(cx),
            Item::VolumeFallback => {
                let on = !preferences.app_volume_falls_back;
                self.change_config(item, on, cx);
            }
        }
        cx.notify();
    }

    /// Para a direita aumenta ou liga; para a esquerda, o contrário.
    fn change_config(&mut self, item: Item, more: bool, cx: &mut Context<Self>) {
        let preferences = Settings::preferences(cx);
        let changes = match item {
            Item::Recents => more != preferences.recent_suggestions,
            Item::VolumeFallback => more != preferences.app_volume_falls_back,
            _ => false,
        };
        if changes {
            self.config_flips[item as usize] += 1;
        }
        match item {
            Item::Columns => {
                let columns = preferences.hub_columns.clamp(1, MAX_COLUMNS);
                let next = if more {
                    columns + 1
                } else {
                    columns.saturating_sub(1)
                };
                Settings::set_hub_columns(next, cx);
                // A grade atrás do painel já muda.
                self.fit_grid(cx);
            }
            Item::ScrollSpeed => {
                let speed = step_scroll_speed(preferences.scroll_speed, more);
                Settings::set_scroll_speed(speed, cx);
            }
            Item::Recents => Settings::set_recent_suggestions(more, cx),
            Item::VolumeFallback => Settings::set_app_volume_falls_back(more, cx),
            Item::ClearRecents => {}
        }
        cx.notify();
    }
}

impl HubView {
    pub(super) fn config(
        &self,
        marked: usize,
        // Quantas vezes cada interruptor mudou desde que o painel abriu.
        flips: [usize; ITEMS],
        strings: &'static Strings,
        colors: Palette,
        cx: &gpui::App,
    ) -> Div {
        let preferences = Settings::preferences(cx);
        let number = |value: String| div().w(px(72.)).flex().justify_center().child(value);
        let rows = Item::ALL.into_iter().enumerate().map(|(row, item)| {
            let step = |label: &'static str, more: bool| {
                let hub = self.hub.clone();
                div()
                    .id(("hub-config-step", row * 2 + usize::from(more)))
                    .size(px(30.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .border_2()
                    .border_color(colors.border)
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        hub.update(cx, |hub, cx| {
                            hub.config = Some(row);
                            hub.change_config(item, more, cx);
                        });
                    })
                    .child(label)
            };
            // Os de ligar e desligar usam o mesmo interruptor do app.
            let toggle = |on: bool| {
                let hub = self.hub.clone();
                let flipped = flips[row];
                switch(
                    ("hub-config-switch", row),
                    on,
                    true,
                    (flipped > 0).then_some(flipped),
                    colors,
                    move |_, _, cx| {
                        // O clique não pode chegar à linha, que desfaria a troca.
                        cx.stop_propagation();
                        hub.update(cx, |hub, cx| {
                            hub.config = Some(row);
                            hub.activate_config(item, cx);
                        });
                    },
                )
            };
            let control = div().flex().flex_none().items_center().gap(px(6.));
            let control = match item {
                Item::Columns => {
                    let columns = preferences.hub_columns.clamp(1, MAX_COLUMNS);
                    control
                        .child(step("−", false))
                        .child(number(columns.to_string()))
                        .child(step("+", true))
                }
                Item::ScrollSpeed => {
                    let speed = preferences
                        .scroll_speed
                        .clamp(MIN_SCROLL_SPEED, MAX_SCROLL_SPEED);
                    control
                        .child(step("−", false))
                        .child(number(format!("{speed}%")))
                        .child(step("+", true))
                }
                Item::Recents => control.child(toggle(preferences.recent_suggestions)),
                Item::VolumeFallback => control.child(toggle(preferences.app_volume_falls_back)),
                Item::ClearRecents => control.child(
                    div()
                        .h(px(30.))
                        .px(px(14.))
                        .flex()
                        .items_center()
                        .rounded(px(8.))
                        .border_2()
                        .border_color(colors.border)
                        .when(preferences.recents.is_empty(), |clear| {
                            clear.text_color(colors.text_muted)
                        })
                        .child(strings.recents_clear),
                ),
            };
            let hub = self.hub.clone();
            div()
                .id(("hub-config", row))
                .flex_none()
                .h(px(46.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(10.))
                .border_2()
                .border_color(if marked == row {
                    colors.accent
                } else {
                    gpui::transparent_black()
                })
                .when(marked == row, |line| line.bg(colors.selected))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    hub.update(cx, |hub, cx| {
                        hub.config = Some(row);
                        hub.activate_config(item, cx);
                    });
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(item.title(strings)),
                )
                .child(control)
        });
        let item = Item::ALL[marked.min(Item::ALL.len() - 1)];
        let card = div()
            .w(px(620.))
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
                    .px(px(10.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_size(px(16.))
                    .child(strings.nav_settings),
            )
            .child(div().flex().flex_col().gap(px(2.)).children(rows))
            // A explicação da opção marcada, com altura fixa para nada pular.
            .child(
                div()
                    .h(px(40.))
                    .px(px(10.))
                    .text_size(px(12.))
                    .text_color(colors.text_muted)
                    .child(item.body(strings)),
            )
            .child(
                div()
                    .px(px(10.))
                    .flex()
                    .gap(px(16.))
                    .text_size(px(12.))
                    .child(hint(&["←", "→"], strings.hub_tip_adjust, false, colors))
                    .child(hint(&["A"], strings.hub_menu_choose, false, colors))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marked_row_stops_at_the_ends() {
        assert_eq!(walk(0, false), 0);
        assert_eq!(walk(0, true), 1);
        assert_eq!(walk(Item::ALL.len() - 1, true), Item::ALL.len() - 1);
    }
}
