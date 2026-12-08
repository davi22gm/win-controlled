//! O popup com as opções de uma janela da grade, aberto com X.

use gpui::{
    Context, Div, InteractiveElement as _, MouseButton, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

use super::{
    Direction, Hub,
    view::{HubView, hint},
};
use crate::{i18n::Strings, theme::Palette};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Open,
    Close,
    Kill,
}

impl Choice {
    const ALL: [Self; 3] = [Self::Open, Self::Close, Self::Kill];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowMenu {
    /// A janela, pelo identificador: a grade pode mudar com o popup aberto.
    pub window: isize,
    pub title: String,
    marked: usize,
    /// "Finalizar tarefa" foi escolhida e espera ser confirmada.
    confirming: bool,
}

impl WindowMenu {
    fn move_to(&mut self, marked: usize) {
        // Sair da opção desfaz a confirmação.
        if marked != self.marked {
            self.marked = marked;
            self.confirming = false;
        }
    }

    pub fn step(&mut self, direction: Direction) {
        let last = Choice::ALL.len() - 1;
        match direction {
            Direction::Up => self.move_to(self.marked.saturating_sub(1)),
            Direction::Down => self.move_to((self.marked + 1).min(last)),
            Direction::Left | Direction::Right => {}
        }
    }

    /// A escolha a executar. Finalizar pede um segundo aperto: o que não foi
    /// salvo se perde.
    fn choose(&mut self, at: usize) -> Option<Choice> {
        let choice = *Choice::ALL.get(at)?;
        self.move_to(at);
        if choice == Choice::Kill && !self.confirming {
            self.confirming = true;
            return None;
        }
        Some(choice)
    }
}

impl Hub {
    /// Abre o popup da janela marcada na grade.
    pub(super) fn open_menu(&mut self, cx: &mut Context<Self>) {
        let window = self.tile.and_then(|at| self.grid.windows.get(at));
        if let Some(window) = window {
            self.menu = Some(WindowMenu {
                window: window.id,
                title: window.title.clone(),
                marked: 0,
                confirming: false,
            });
            cx.notify();
        }
    }

    pub(super) fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    /// Escolhe a opção marcada ou a de posição `at`, num clique.
    pub(super) fn choose_menu(&mut self, at: Option<usize>, cx: &mut Context<Self>) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        let window = menu.window;
        let Some(choice) = menu.choose(at.unwrap_or(menu.marked)) else {
            cx.notify();
            return;
        };
        self.menu = None;
        match choice {
            Choice::Open => {
                if let Some(at) = self
                    .grid
                    .windows
                    .iter()
                    .position(|known| known.id == window)
                {
                    self.switch_to(at, cx);
                }
            }
            // A grade se atualiza sozinha quando a janela sumir.
            Choice::Close => self.windows.close(window),
            Choice::Kill => self.windows.kill(window),
        }
        cx.notify();
    }
}

impl HubView {
    pub(super) fn menu(
        &self,
        menu: &WindowMenu,
        strings: &'static Strings,
        colors: Palette,
    ) -> Div {
        let options = Choice::ALL.into_iter().enumerate().map(|(at, choice)| {
            let label = match choice {
                Choice::Open => strings.hub_window_open,
                Choice::Close => strings.hub_window_close,
                Choice::Kill if menu.confirming => strings.hub_window_confirm,
                Choice::Kill => strings.hub_window_kill,
            };
            let marked = menu.marked == at;
            let danger = choice == Choice::Kill;
            let hub = self.hub.clone();
            div()
                .id(("window-option", at))
                .h(px(44.))
                .px(px(14.))
                .flex()
                .items_center()
                .rounded(px(10.))
                .border_2()
                .border_color(if marked { colors.accent } else { colors.border })
                .when(marked && !danger, |option| {
                    option.bg(colors.accent).text_color(colors.on_accent)
                })
                .when(marked && danger, |option| {
                    option
                        .bg(colors.danger)
                        .border_color(colors.danger)
                        .text_color(colors.on_danger)
                })
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    // Fora do desenho: abrir a janela fecha o HUB.
                    let hub = hub.clone();
                    cx.defer(move |cx| {
                        hub.update(cx, |hub, cx| hub.choose_menu(Some(at), cx));
                    });
                })
                .child(label)
        });
        let hub = self.hub.clone();
        let card = div()
            .w(px(340.))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .rounded(px(16.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.surface)
            .shadow_lg()
            // Um clique no cartão não chega ao fundo.
            .occlude()
            .child(
                div()
                    .pb(px(4.))
                    .truncate()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(menu.title.clone()),
            )
            .children(options)
            .child(
                div()
                    .pt(px(4.))
                    .flex()
                    .gap(px(14.))
                    .text_size(px(12.))
                    .child(hint(&["A"], strings.hub_menu_choose, false, colors))
                    .child(hint(&["B"], strings.hub_hint_close, false, colors)),
            );
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::black().opacity(0.5))
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                hub.update(cx, |hub, cx| hub.close_menu(cx));
            })
            .child(card.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn killing_asks_to_be_confirmed_and_leaving_cancels() {
        let mut menu = WindowMenu {
            window: 1,
            title: String::new(),
            marked: 0,
            confirming: false,
        };
        assert_eq!(menu.choose(1), Some(Choice::Close));
        assert_eq!(menu.choose(2), None);
        menu.step(Direction::Up);
        menu.step(Direction::Down);
        assert_eq!(menu.choose(2), None);
        assert_eq!(menu.choose(2), Some(Choice::Kill));
    }
}
