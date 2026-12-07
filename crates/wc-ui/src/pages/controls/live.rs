//! O teste ao vivo: analógicos, gatilhos, direcional e botões.

use gpui::{
    Div, Hsla, ParentElement as _, Styled as _, div, prelude::FluentBuilder as _, px, relative,
};
use wc_core::input::{Input, Stick};

use crate::{i18n::Strings, theme::Palette};

const STICK: f32 = 96.;
const DOT: f32 = 12.;
const BAR: f32 = 180.;
/// Os botões de um controle de Xbox, na ordem em que são lidos.
const XBOX: [&str; 11] = [
    "A", "B", "X", "Y", "LB", "RB", "Back", "Start", "LS", "RS", "Guide",
];

pub fn test(input: &Input, strings: &'static Strings, colors: Palette) -> Div {
    let sticks = input.sticks.iter().enumerate().map(|(index, &position)| {
        let name = match index {
            0 => strings.test_left_stick,
            _ => strings.test_right_stick,
        };
        stick(name, position, colors)
    });
    let triggers = input.triggers.iter().enumerate().map(|(index, &value)| {
        let name = if index == 0 { "LT" } else { "RT" };
        bar(name.into(), value, colors)
    });
    let axes = input.axes.iter().enumerate().map(|(index, &value)| {
        let name = format!("{} {}", strings.test_axis, index + 1);
        bar(name, (value + 1.) / 2., colors)
    });
    let dpad = input.dpad.map(|pressed| {
        row().children(
            ["↑", "→", "↓", "←"]
                .into_iter()
                .zip(pressed)
                .map(|(name, on)| key(name.into(), on, colors)),
        )
    });
    let buttons = row().children(input.buttons.iter().enumerate().map(|(index, &on)| {
        let name = match XBOX.get(index) {
            Some(name) if input.xbox => (*name).to_string(),
            _ => (index + 1).to_string(),
        };
        key(name, on, colors)
    }));

    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(row().gap(px(24.)).children(sticks))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(triggers)
                .children(axes),
        )
        .children(dpad)
        .child(buttons)
}

fn row() -> Div {
    div().flex().flex_wrap().gap(px(6.))
}

fn stick(name: &'static str, position: Stick, colors: Palette) -> Div {
    let place = |value: f32| px((value + 1.) / 2. * (STICK - DOT - 2.));
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.))
        .child(
            div()
                .relative()
                .size(px(STICK))
                .rounded_full()
                .border_1()
                .border_color(colors.border)
                .bg(colors.raised)
                .child(
                    div()
                        .absolute()
                        .left(place(position.x))
                        .top(place(-position.y))
                        .size(px(DOT))
                        .rounded_full()
                        .bg(colors.accent),
                ),
        )
        .child(small(colors.text_secondary).child(name))
        .child(small(colors.text_muted).child(format!("{:+.2}  {:+.2}", position.x, position.y)))
}

/// Uma barra de 0 a 1 com a porcentagem.
fn bar(name: String, value: f32, colors: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(small(colors.text_secondary).w(px(44.)).child(name))
        .child(
            div()
                .w(px(BAR))
                .h(px(8.))
                .rounded_full()
                .overflow_hidden()
                .bg(colors.selected)
                .child(div().h_full().w(relative(value)).bg(colors.accent)),
        )
        .child(small(colors.text_muted).child(format!("{:.0}%", value * 100.)))
}

/// Um botão ou direção, aceso enquanto pressionado.
fn key(name: String, on: bool, colors: Palette) -> Div {
    small(colors.text_secondary)
        .min_w(px(30.))
        .h(px(26.))
        .px(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(7.))
        .border_1()
        .border_color(colors.border)
        .when(on, |key| {
            key.bg(colors.accent)
                .border_color(colors.accent)
                .text_color(colors.on_accent)
        })
        .child(name)
}

fn small(color: Hsla) -> Div {
    div().text_size(px(11.5)).text_color(color)
}
