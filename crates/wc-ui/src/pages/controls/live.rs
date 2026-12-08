//! O teste ao vivo: analógicos, gatilhos, direcional e botões.

use gpui::{
    Bounds, Canvas, ContentMask, Div, Hsla, ParentElement as _, Styled as _, canvas, div, fill,
    point, prelude::FluentBuilder as _, px, relative, size, svg,
};
use wc_core::{
    input::{Input, Stick},
    profile::Range,
};

use crate::{assets::IconName, i18n::Strings, theme::Palette};

pub const STICK: f32 = 96.;
const DOT: f32 = 12.;
const BAR: f32 = 180.;
const SONY: u16 = 0x054c;
const KEY: f32 = 30.;
/// As medidas do desenho do controle.
const PAD_WIDTH: f32 = 460.;
const PAD_HEIGHT: f32 = 300.;
/// Quanto o analógico do desenho anda do centro.
const STICK_TRAVEL: f32 = 11.;
/// A coluna dos ajustes quando fica ao lado, e o espaço em volta do traço.
const ADJUST_WIDTH: f32 = 324.;
const GAP: f32 = 14.;
const TRIGGER_RADIUS: f32 = 8.;
/// A largura de cada analógico nos ajustes.
pub const SLOT: f32 = 148.;

/// Um botão do desenho: o nome e a posição dele na leitura.
type Key = (&'static str, usize);

/// Onde cada botão fica no controle padrão.
struct Layout {
    /// Cima, esquerda, direita e baixo.
    face: [Key; 4],
    shoulders: [Key; 2],
    /// Select, Guide e Start.
    center: [Key; 3],
    /// Os cliques dos dois analógicos.
    clicks: [Key; 2],
}

impl Layout {
    fn holds(&self, index: usize) -> bool {
        self.face
            .iter()
            .chain(&self.shoulders)
            .chain(&self.center)
            .chain(&self.clicks)
            .any(|&(_, at)| at == index)
    }
}

/// `None` quando não se sabe qual botão fica onde: um controle genérico que não
/// é de Xbox nem da Sony só tem os números.
fn layout(xbox: bool, vendor: u16) -> Option<Layout> {
    if xbox {
        // Lidos como A, B, X, Y, LB, RB, Back, Start, LS, RS e Guide.
        Some(Layout {
            face: [("Y", 3), ("X", 2), ("B", 1), ("A", 0)],
            shoulders: [("LB", 4), ("RB", 5)],
            center: [("Select", 6), ("Guide", 10), ("Start", 7)],
            clicks: [("LS", 8), ("RS", 9)],
        })
    } else if vendor == SONY {
        // O HID da Sony conta quadrado, xis, círculo, triângulo, L1, R1, L2, R2,
        // Share, Options, L3, R3 e PS.
        Some(Layout {
            face: [("△", 3), ("□", 0), ("○", 2), ("✕", 1)],
            shoulders: [("L1", 4), ("R1", 5)],
            center: [("Share", 8), ("PS", 12), ("Options", 9)],
            clicks: [("L3", 10), ("R3", 11)],
        })
    } else {
        None
    }
}

/// O desenho do controle e, separados dele por um traço, os ajustes dos
/// analógicos e gatilhos: à direita (`beside`) ou, sem espaço, abaixo. O que o aparelho tiver além do controle padrão fica logo abaixo do
/// desenho. `sticks` (esquerdo e direito) e `triggers` vêm prontos, com os
/// limites editáveis.
pub fn test(
    input: &Input,
    sticks: Vec<Div>,
    triggers: Div,
    vendor: u16,
    beside: bool,
    strings: &'static Strings,
    colors: Palette,
) -> Div {
    let layout = layout(input.xbox, vendor);
    let extras: Vec<Div> = input
        .buttons
        .iter()
        .enumerate()
        .filter(|(index, _)| layout.as_ref().is_none_or(|layout| !layout.holds(*index)))
        .map(|(index, &on)| key((index + 1).to_string(), on, colors))
        .collect();
    let axes = input.axes.iter().enumerate().map(|(index, &value)| {
        let name = format!("{} {}", strings.test_axis, index + 1);
        bar(name, (value + 1.) / 2., colors)
    });

    let drawing = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(12.))
        .w(px(PAD_WIDTH))
        .max_w_full()
        .child(pad(input, layout.as_ref(), colors))
        .when(!extras.is_empty(), |test| {
            test.child(small(colors.text_muted).child(strings.test_extras))
                .child(row().children(extras))
        })
        .children(axes);
    let adjustments = div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(12.))
        .w(px(if beside { ADJUST_WIDTH } else { PAD_WIDTH }))
        .max_w_full()
        .child(
            div()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(strings.test_adjust),
        )
        .child(row().gap(px(16.)).children(sticks))
        .child(triggers);

    let separator = div().flex_none().bg(colors.border);
    if beside {
        div()
            .flex()
            .gap(px(GAP))
            .child(drawing)
            .child(separator.w(px(1.)))
            .child(adjustments)
    } else {
        div()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(drawing)
            .child(separator.h(px(1.)).w(px(PAD_WIDTH)).max_w_full())
            .child(adjustments)
    }
}

/// Se o desenho e os ajustes cabem lado a lado numa janela desta largura. O que
/// sobra para eles é a janela menos a navegação, as margens e a lista.
pub fn fits_beside(window: f32, sidebar: bool) -> bool {
    let taken = if sidebar { 438. } else { 386. };
    window - taken >= PAD_WIDTH + ADJUST_WIDTH + 2. * GAP + 1.
}

/// O controle visto de frente. As posições são o centro de cada peça, nas
/// medidas dos desenhos `pad-body.svg` e `pad-line.svg`.
fn pad(input: &Input, layout: Option<&Layout>, colors: Palette) -> Div {
    let shape = |name: IconName, color| {
        svg()
            .path(name.path())
            .absolute()
            .top_0()
            .left_0()
            .w(px(PAD_WIDTH))
            .h(px(PAD_HEIGHT))
            .text_color(color)
    };
    let mut pad = div()
        .relative()
        .flex_none()
        .w(px(PAD_WIDTH))
        .h(px(PAD_HEIGHT))
        .child(shape(IconName::PadBody, colors.raised))
        .child(shape(IconName::PadLine, colors.text_muted.opacity(0.6)));

    // Os gatilhos enchem de baixo para cima conforme o aperto.
    for (index, (name, x)) in [("LT", 122.), ("RT", 338.)].into_iter().enumerate() {
        if let Some(&value) = input.triggers.get(index) {
            let fill = rising_fill(value, colors.accent.opacity(0.75))
                .absolute()
                .top_0()
                .left_0()
                .size_full();
            let trigger = button_shape(false, colors)
                .relative()
                .child(fill)
                .child(div().relative().child(name));
            pad = pad.child(place(x, 16., 52., 24., trigger.rounded(px(TRIGGER_RADIUS))));
        }
    }

    let pressed = |index: usize| input.buttons.get(index).copied().unwrap_or(false);
    // Os analógicos se movem e acendem com o clique.
    let clicks = layout.map(|layout| layout.clicks);
    for (side, (x, y)) in [(120., 114.), (290., 170.)].into_iter().enumerate() {
        if let Some(position) = input.sticks.get(side) {
            let click = clicks.map(|clicks| clicks[side]);
            let on = click.is_some_and(|(_, index)| pressed(index));
            let ring = div()
                .size_full()
                .rounded_full()
                .border_1()
                .border_color(colors.text_muted.opacity(0.45))
                .bg(colors.surface);
            let cap = button_shape(on, colors)
                .rounded_full()
                .children(click.map(|(name, _)| name));
            pad = pad.child(place(x, y, 60., 60., ring)).child(place(
                x + position.x * STICK_TRAVEL,
                y - position.y * STICK_TRAVEL,
                34.,
                34.,
                cap,
            ));
        }
    }

    if let Some(dpad) = input.dpad {
        let [up, right, down, left] = dpad;
        for (name, on, x, y) in [
            ("↑", up, 172., 147.),
            ("←", left, 149., 170.),
            ("→", right, 195., 170.),
            ("↓", down, 172., 193.),
        ] {
            let key = button_shape(on, colors).rounded(px(5.)).child(name);
            pad = pad.child(place(x, y, 23., 23., key));
        }
    }

    let Some(layout) = layout else {
        return pad;
    };
    let [left, right] = layout.shoulders;
    let [select, guide, start] = layout.center;
    let [top, west, east, bottom] = layout.face;
    let keys = [
        (left, 122., 41., 84., 18.),
        (right, 338., 41., 84., 18.),
        (guide, 230., 88., 48., 24.),
        (select, 202., 116., 48., 22.),
        (start, 258., 116., 48., 22.),
        (top, 340., 87., 28., 28.),
        (west, 313., 114., 28., 28.),
        (east, 367., 114., 28., 28.),
        (bottom, 340., 141., 28., 28.),
    ];
    // Um botão que o aparelho não tem deixa o lugar vazio.
    pad.children(
        keys.into_iter()
            .filter(|((_, index), ..)| *index < input.buttons.len())
            .map(|((name, index), x, y, width, height)| {
                let key = button_shape(pressed(index), colors)
                    .rounded_full()
                    .child(name);
                place(x, y, width, height, key)
            }),
    )
}

/// Enche de baixo para cima até `value`, com o formato da peça: o recorte do
/// GPUI é reto, então a forma inteira é pintada e só a parte de baixo aparece.
fn rising_fill(value: f32, color: Hsla) -> Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let height = bounds.size.height * value.clamp(0., 1.);
            let part = Bounds::new(
                point(bounds.left(), bounds.bottom() - height),
                size(bounds.size.width, height),
            );
            window.with_content_mask(Some(ContentMask { bounds: part }), |window| {
                // Por dentro da borda de 1 px.
                window.paint_quad(fill(bounds, color).corner_radii(px(TRIGGER_RADIUS - 1.)));
            });
        },
    )
}

/// Uma peça centrada em (`x`, `y`) no desenho.
fn place(x: f32, y: f32, width: f32, height: f32, piece: Div) -> Div {
    div()
        .absolute()
        .left(px(x - width / 2.))
        .top(px(y - height / 2.))
        .w(px(width))
        .h(px(height))
        .child(piece.size_full())
}

/// A aparência de um botão do desenho, aceso enquanto pressionado.
fn button_shape(on: bool, colors: Palette) -> Div {
    small(colors.text_secondary)
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(colors.text_muted.opacity(0.45))
        .bg(colors.selected)
        .when(on, |button| {
            button
                .bg(colors.accent)
                .border_color(colors.accent)
                .text_color(colors.on_accent)
        })
}

fn row() -> Div {
    div().flex().flex_wrap().gap(px(6.))
}

/// O desenho de um analógico: os círculos são a zona morta e o alcance, e o
/// ponto é a posição já ajustada.
pub fn stick(name: &'static str, position: Stick, range: Range, colors: Palette) -> Div {
    let ring = |percent: u8, color: Hsla| {
        let size = f32::from(percent) / 100. * (STICK - 2.);
        let offset = px((STICK - 2. - size) / 2.);
        div()
            .absolute()
            .left(offset)
            .top(offset)
            .size(px(size))
            .rounded_full()
            .border_1()
            .border_color(color)
    };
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
                .child(ring(range.max, colors.accent.opacity(0.45)))
                .child(ring(range.min, colors.warning))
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
        .min_w(px(KEY))
        .h(px(KEY))
        .px(px(6.))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_adjustments_go_below_only_without_room() {
        // A janela padrão, com a navegação em cima, e a menor.
        assert!(fits_beside(1200., false));
        assert!(!fits_beside(860., false));
        assert!(!fits_beside(1200., true));
    }

    #[test]
    fn every_known_button_has_its_place() {
        let xbox = layout(true, 0x2dc8).unwrap();
        assert_eq!(xbox.face.map(|(name, _)| name), ["Y", "X", "B", "A"]);
        assert!((0..11).all(|index| xbox.holds(index)));
        assert!(!xbox.holds(11));

        let sony = layout(false, SONY).unwrap();
        assert_eq!(sony.face[3], ("✕", 1));
        // L2, R2 e o touchpad ficam abaixo do desenho.
        assert!([6, 7, 13].iter().all(|&index| !sony.holds(index)));
        assert!(layout(false, 0x2dc8).is_none());
    }
}
