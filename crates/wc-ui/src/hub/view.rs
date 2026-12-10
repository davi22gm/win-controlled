//! O desenho do HUB, do teclado virtual e do cursor.

use gpui::{
    AnyElement, Context, Div, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use wc_core::{
    hub::{PadButton, PadState, key_name},
    keyboard::{Key, Keyboard, ROWS},
    recent::Recent,
    windows::MARGIN,
};

use super::{Hub, mixer, suboption};
use crate::{
    assets::IconName, components::icon, i18n::Strings, settings::Settings, shell::FONT_FAMILY,
    theme::Palette,
};

/// A largura de uma tecla comum e o espaço entre elas.
const UNIT: f32 = 56.;
const GAP: f32 = 6.;

/// Um botão do controle desenhado: redondo, alongando para nomes maiores.
fn pad_button(name: &'static str, on: bool, colors: Palette) -> Div {
    div()
        .h(px(22.))
        .min_w(px(22.))
        .px(px(if name.len() > 1 { 7. } else { 0. }))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(colors.text_muted.opacity(0.6))
        .bg(colors.selected)
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(colors.text)
        .when(on, |button| {
            button
                .bg(colors.accent)
                .border_color(colors.accent)
                .text_color(colors.on_accent)
        })
        .child(name)
}

/// Os botões e o que eles fazem. Apertados, os botões acendem.
pub(super) fn hint(
    buttons: &[&'static str],
    action: &'static str,
    on: bool,
    colors: Palette,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .children(buttons.iter().map(|&name| pad_button(name, on, colors)))
        .child(
            div()
                .pl(px(2.))
                .text_color(if on { colors.text } else { colors.text_muted })
                .child(action),
        )
}

pub struct HubView {
    pub(super) hub: Entity<Hub>,
    _hub: Subscription,
}

impl HubView {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&hub, |_, _, cx| cx.notify());
        Self {
            hub,
            _hub: subscription,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn option(
        &self,
        index: usize,
        name: IconName,
        label: &'static str,
        marked: bool,
        active: bool,
        // O nome da subopção e se ela está marcada.
        below: Option<(&'static str, bool)>,
        colors: Palette,
    ) -> impl IntoElement + use<> {
        let hub = self.hub.clone();
        let below = below.map(|(label, marked)| {
            let hub = self.hub.clone();
            div()
                .id(("hub-suboption", index))
                .w(px(132.))
                .h(px(34.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(10.))
                .border_2()
                .border_color(if marked { colors.accent } else { colors.border })
                .bg(colors.raised)
                .text_color(colors.text)
                .text_size(px(12.5))
                .when(marked, |below| {
                    below.bg(colors.accent).text_color(colors.on_accent)
                })
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    let hub = hub.clone();
                    cx.defer(move |cx| {
                        hub.update(cx, |hub, cx| {
                            if let Some(below) = suboption(index) {
                                hub.choose_below(below, cx);
                            }
                        });
                    });
                })
                .child(label)
        });
        let (background, foreground) = if active {
            (colors.accent, colors.on_accent)
        } else {
            (colors.raised, colors.text)
        };
        let main = div()
            .id(("hub-option", index))
            .relative()
            .w(px(132.))
            .h(px(96.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .rounded(px(16.))
            .border_3()
            .border_color(if marked {
                // Sobre o preenchimento, o destaque precisa de outra cor.
                if active { colors.text } else { colors.accent }
            } else {
                colors.border
            })
            .bg(background)
            .text_color(foreground)
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                // Fora do desenho: escolher pode fechar esta janela.
                let hub = hub.clone();
                cx.defer(move |cx| hub.update(cx, |hub, cx| hub.choose(index, cx)));
            })
            .child(icon(name, 26., foreground))
            .child(label)
            .when(active, |option| {
                option.child(div().absolute().top(px(8.)).right(px(8.)).child(icon(
                    IconName::Check,
                    16.,
                    foreground,
                )))
            });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(main)
            .children(below)
    }

    #[allow(clippy::too_many_arguments)]
    fn keyboard(
        &self,
        keyboard: &Keyboard,
        focused: bool,
        // A largura de uma tecla comum nesta janela.
        unit: f32,
        // As teclas acesas e os botões apertados agora.
        flashed: Option<(usize, usize)>,
        pad: &PadState,
        // A linha das sugestões, quando ligada e com algo guardado.
        recents: Option<AnyElement>,
        strings: &'static Strings,
        colors: Palette,
    ) -> Div {
        let rows = ROWS.iter().enumerate().map(|(row, caps)| {
            let keys = caps.iter().enumerate().map(|(column, &(key, width))| {
                let selected = focused && keyboard.row == row && keyboard.column == column;
                let latched = match key {
                    Key::Shift => keyboard.shift,
                    _ if keyboard.picked.contains(&key) => true,
                    Key::Modifier(code, _) => keyboard.modifiers.contains(&code),
                    _ => false,
                };
                let order = keyboard.picked.iter().position(|&picked| picked == key);
                let badge = order.map(|order| {
                    div()
                        .absolute()
                        .top(px(2.))
                        .right(px(2.))
                        .size(px(17.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border_1()
                        .border_color(colors.on_accent)
                        .bg(colors.accent)
                        .text_size(px(10.5))
                        .text_color(colors.on_accent)
                        .child((order + 1).to_string())
                });
                let label: String = match key {
                    Key::Char(low, high) => if keyboard.shift { high } else { low }.to_string(),
                    Key::Code(_, label) | Key::Modifier(_, label) => label.into(),
                    Key::Shift => "⇧ Shift".into(),
                    Key::Space => strings.hub_space.into(),
                    Key::Close => strings.hub_close_keyboard.into(),
                };
                let hub = self.hub.clone();
                div()
                    .id(("key", row * 100 + column))
                    .relative()
                    .w(px(unit * width + GAP * (width - 1.)))
                    .h(px(unit * 0.82))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(9.))
                    .border_2()
                    .border_color(if selected {
                        colors.accent
                    } else {
                        colors.border
                    })
                    .bg(colors.raised)
                    .when(latched, |cap| {
                        cap.bg(colors.accent.opacity(0.3))
                            .text_color(colors.text)
                            .border_color(colors.accent)
                    })
                    .when(selected, |cap| {
                        cap.bg(colors.accent).text_color(colors.on_accent)
                    })
                    .when(flashed == Some((row, column)), |cap| {
                        cap.bg(colors.text)
                            .text_color(colors.background)
                            .border_color(colors.text)
                    })
                    .text_size(px(if label.chars().count() > 1 {
                        unit * 0.24
                    } else {
                        unit * 0.36
                    }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        let hub = hub.clone();
                        cx.defer(move |cx| {
                            hub.update(cx, |hub, cx| hub.click_key(row, column, key, cx));
                        });
                    })
                    .child(label)
                    .children(badge)
            });
            div().flex().justify_center().gap(px(GAP)).children(keys)
        });
        let held = |button| pad.holds(button);
        let hints: [(&[&'static str], &'static str, bool); 7] = [
            (&["A"], strings.hub_hint_press, held(PadButton::A)),
            (&["B"], strings.hub_hint_close, held(PadButton::B)),
            (&["X"], strings.hub_hint_erase, held(PadButton::X)),
            (&["Y"], strings.hub_hint_shift, held(PadButton::Y)),
            (&["Start"], "Enter", held(PadButton::Start)),
            (
                &["LB", "RB"],
                strings.hub_hint_caret,
                held(PadButton::LB) || held(PadButton::RB),
            ),
            (&["LT"], strings.hub_hint_combine, held(PadButton::LT)),
        ];
        let hints = hints.map(|(buttons, action, on)| hint(buttons, action, on, colors));
        // O fim do que vem antes do cursor e o começo do que vem depois.
        let before = keyboard.typed.before();
        let skip = before.chars().count().saturating_sub(60);
        let before: String = before.chars().skip(skip).collect();
        let after: String = keyboard.typed.after().chars().take(30).collect();
        let combo: Vec<String> = keyboard
            .modifiers
            .iter()
            .map(|&key| key_name(key))
            .collect();
        let combo = (!combo.is_empty()).then(|| {
            div()
                .flex_none()
                .mr(px(10.))
                .px(px(10.))
                .rounded(px(7.))
                .bg(colors.accent)
                .text_color(colors.on_accent)
                .text_size(px(14.))
                .child(format!("{} + …", combo.join(" + ")))
        });
        let preview = div()
            .h(px(40.))
            .px(px(14.))
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .rounded(px(10.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.background)
            .text_size(px(18.))
            .children(combo)
            .child(before)
            .child(div().w(px(2.)).h(px(22.)).flex_none().bg(colors.accent))
            .child(after)
            .when(keyboard.typed.is_empty(), |preview| {
                preview.child(
                    div()
                        .pl(px(8.))
                        .text_size(px(14.))
                        .text_color(colors.text_muted)
                        .child(strings.hub_preview_hint),
                )
            });
        div()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .p(px(14.))
            .rounded(px(18.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.surface)
            .child(preview)
            .children(recents)
            .children(rows)
            .child(
                div()
                    .pt(px(6.))
                    .flex()
                    .justify_center()
                    .gap(px(18.))
                    .text_size(px(12.))
                    .children(hints),
            )
    }
}

impl HubView {
    /// As sugestões numa linha só, as mais recentes à esquerda, rolando com a
    /// seleção.
    fn recents(
        &self,
        items: &[Recent],
        chosen: Option<usize>,
        scroll: &ScrollHandle,
        width: f32,
        colors: Palette,
    ) -> impl IntoElement + use<> {
        let chips = items.iter().enumerate().map(|(at, item)| {
            let hub = self.hub.clone();
            let marked = chosen == Some(at);
            div()
                .id(("recent", at))
                .flex_none()
                .max_w(px(220.))
                .h(px(30.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded_full()
                .border_2()
                .border_color(if marked { colors.accent } else { colors.border })
                .bg(colors.raised)
                .when(marked, |chip| {
                    chip.bg(colors.accent).text_color(colors.on_accent)
                })
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    hub.update(cx, |hub, cx| hub.use_recent(at, cx));
                })
                .child(div().truncate().child(item.label()))
        });
        div()
            .id("recents")
            .w(px(width))
            .flex()
            .gap(px(GAP))
            .overflow_x_scroll()
            .track_scroll(scroll)
            .children(chips)
    }
}

impl Render for HubView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Settings::palette(window.appearance(), cx);
        let strings = Settings::strings(cx);
        let hub = self.hub.read(cx);
        let (open, option, cursor) = (hub.open, hub.option, hub.cursor);
        let tv = hub.tv.on;
        let below = hub.below;
        // Com a marcação na subopção, a opção de cima não aparece marcada.
        let marked = |at| option == Some(at) && !(below && suboption(at).is_some());
        let marked_below = |at| option == Some(at) && below;
        // Já fechado, a janela só espera os botões serem soltos.
        let closed = !hub.showing();
        let keyboard = hub.keyboard.clone();
        let pad = hub.pad.clone();
        let flashed = hub.flashed.as_ref().map(|(at, _)| *at);
        // O teclado encolhe em telas estreitas.
        let unit = ((window.viewport_size().width.as_f32() - 80. - 14. * GAP) / 15.5).min(UNIT);

        // Com o teclado aberto, LB e RB movem o cursor de texto.
        let shoulder = |name: &'static str, button| {
            keyboard.is_none().then(|| {
                div().h(px(96.)).flex().items_center().child(hint(
                    &[name],
                    "",
                    pad.holds(button),
                    colors,
                ))
            })
        };
        let options = open.then(|| {
            div()
                .flex()
                .justify_center()
                .items_start()
                .gap(px(14.))
                .pt(px(36.))
                .children(shoulder("LB", PadButton::LB))
                .child(self.option(
                    0,
                    IconName::Keyboard,
                    strings.hub_show_keyboard,
                    marked(0),
                    keyboard.is_some(),
                    None,
                    colors,
                ))
                .child(self.option(
                    1,
                    IconName::Pointer,
                    strings.hub_show_cursor,
                    marked(1),
                    cursor,
                    None,
                    colors,
                ))
                .child(self.option(
                    2,
                    IconName::Monitor,
                    strings.hub_tv,
                    marked(2),
                    tv,
                    Some((strings.hub_tv_preferences, marked_below(2))),
                    colors,
                ))
                .child(self.option(
                    3,
                    IconName::Camera,
                    strings.hub_screenshot,
                    marked(3),
                    false,
                    None,
                    colors,
                ))
                .child(self.option(
                    4,
                    IconName::Settings,
                    strings.nav_settings,
                    marked(4),
                    false,
                    Some((strings.nav_shortcuts, marked_below(4))),
                    colors,
                ))
                .child(self.option(
                    5,
                    IconName::Close,
                    strings.hub_close,
                    marked(5),
                    false,
                    None,
                    colors,
                ))
                .children(shoulder("RB", PadButton::RB))
        });
        let tile = hub.tile;
        let level = hub.level;
        let editing = hub.editing;
        let mixer = open.then(|| self.mixer(&hub.mixer, level, editing, strings, colors));
        let chip = hub.chip;
        let preferences = Settings::preferences(cx);
        // A mesma largura das fileiras de teclas.
        let width = 15.5 * unit + 14. * GAP;
        let recents =
            (preferences.recent_suggestions && !preferences.recents.is_empty()).then(|| {
                self.recents(&preferences.recents, chip, &hub.chips, width, colors)
                    .into_any_element()
            });
        // Só o HUB mostra as janelas; o teclado sozinho não.
        let windows = open.then(|| self.grid(&hub.grid, tile, strings, colors));
        // As dicas da grade acendem com os botões.
        let tips = (open && !hub.grid.windows.is_empty()).then(|| {
            let focused = tile.is_some() && hub.menu.is_none();
            div()
                .flex()
                .flex_none()
                .gap(px(12.))
                .px(px(MARGIN))
                .text_size(px(12.))
                .child(hint(
                    &["A"],
                    strings.hub_tip_open,
                    focused && pad.holds(PadButton::A),
                    colors,
                ))
                .child(hint(
                    &["X"],
                    strings.hub_tip_more,
                    focused && pad.holds(PadButton::X),
                    colors,
                ))
        });
        let notice = hub.notice.as_ref().map(|&(saved, _)| {
            let (color, text) = if saved {
                (colors.accent, strings.hub_screenshot_saved)
            } else {
                (colors.warning, strings.hub_screenshot_failed)
            };
            div().flex_none().flex().justify_center().child(
                div()
                    .px(px(14.))
                    .py(px(8.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(color)
                    .bg(colors.raised)
                    .child(text),
            )
        });
        // Sempre as mesmas, com ou sem o foco no mixer, para nada se mexer; as
        // que valem acendem com o botão.
        let volume_tips = open.then(|| {
            let marked = level.is_some() && hub.menu.is_none();
            let sideways = pad.holds(PadButton::Left) || pad.holds(PadButton::Right);
            div()
                .w(px(mixer::WIDTH))
                .flex_none()
                .flex()
                .gap(px(10.))
                .pr(px(20.))
                .text_size(px(12.))
                .child(hint(
                    &["A"],
                    strings.hub_tip_adjust,
                    marked && pad.holds(PadButton::A),
                    colors,
                ))
                .child(hint(
                    &["←", "→"],
                    strings.hub_tip_volume,
                    marked && editing && sideways,
                    colors,
                ))
                .child(hint(
                    &["B"],
                    strings.hub_tip_done,
                    marked && pad.holds(PadButton::B),
                    colors,
                ))
        });
        // As da grade à esquerda e as do mixer à direita, na mesma linha.
        let tips = open.then(|| {
            div()
                .flex()
                .flex_none()
                .child(div().flex_1().min_w_0().children(tips))
                .children(volume_tips)
        });
        let panel = hub
            .panel
            .as_ref()
            .map(|panel| self.shortcuts(panel, hub.recording, hub.rejected, strings, colors, cx));
        let tv_preferences = hub
            .tv_preferences
            .then(|| self.tv_preferences(strings, colors, cx));
        let config = hub
            .config
            .map(|row| self.config(row, hub.config_flips, strings, colors, cx));
        let popup = hub
            .menu
            .as_ref()
            .map(|menu| self.menu(menu, strings, colors));
        let board = keyboard.map(|keyboard| {
            self.keyboard(
                &keyboard,
                option.is_none() && tile.is_none() && chip.is_none() && level.is_none(),
                unit,
                flashed,
                &pad,
                recents,
                strings,
                colors,
            )
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(18.))
            .when(closed, |root| root.invisible())
            .text_color(colors.text)
            .text_size(px(14.))
            .font_family(FONT_FAMILY)
            // O HUB escurece o que está atrás; só o teclado não.
            .when(open, |root| root.bg(colors.background.opacity(0.82)))
            .child(div().flex_none().children(options))
            // A grade ocupa o que sobra entre as opções e o teclado.
            .children(notice)
            .children(tips)
            // As janelas à esquerda e o mixer à direita.
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(div().flex_1().min_w_0().h_full().children(windows))
                    .children(mixer),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_center()
                    .pb(px(18.))
                    .children(board),
            )
            .children(popup)
            .children(panel)
            .children(tv_preferences)
            .children(config)
    }
}
