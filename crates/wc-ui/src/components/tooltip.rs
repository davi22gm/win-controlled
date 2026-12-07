use gpui::{
    Context, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window, div, px,
};

use crate::settings::Settings;

/// Dica exibida ao pousar o ponteiro sobre um botão de ícone.
pub struct Tooltip {
    label: SharedString,
}

impl Tooltip {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
        }
    }
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Settings::palette(window.appearance(), cx);

        // O recuo afasta a dica do ponteiro.
        div().pl(px(12.)).pt(px(4.)).child(
            div()
                .px(px(9.))
                .py(px(5.))
                .rounded(px(7.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.raised)
                .shadow_md()
                // Dicas longas quebram em linhas.
                .max_w(px(320.))
                .text_size(px(12.))
                .text_color(colors.text)
                .child(self.label.clone()),
        )
    }
}
