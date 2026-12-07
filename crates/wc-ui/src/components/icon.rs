use gpui::{Hsla, Styled as _, Svg, px, svg};

use crate::assets::IconName;

/// Ícone monocromático pintado com a cor informada.
pub fn icon(name: IconName, size: f32, color: Hsla) -> Svg {
    svg()
        .path(name.path())
        .size(px(size))
        .flex_none()
        .text_color(color)
}
