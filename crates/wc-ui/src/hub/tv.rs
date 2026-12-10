//! O modo Controle de TV, para usar o PC do sofá: o analógico esquerdo rola, o
//! direcional vira as setas do teclado e o cursor aparece só enquanto é movido.
//! Vale com o HUB e o teclado fora da tela, que têm os próprios comandos.

use std::time::Duration;

use gpui::{Context, Task};
use wc_core::{
    hub::{PadButton, PadState},
    pointer,
};

use super::{Hub, REPEAT_AFTER, REPEAT_EVERY, TICK};
use crate::settings::Settings;

/// Quanto o cursor fica na tela depois de parar.
const LINGER: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Tv {
    pub on: bool,
    /// O cursor apareceu porque o analógico direito se moveu.
    pub cursor: bool,
    hiding: Option<Task<()>>,
    scrolling: Option<Task<()>>,
    /// A seta segurada e a tarefa que a repete.
    arrow: Option<(PadButton, Task<()>)>,
}

/// A direção do direcional que está apertada e a tecla dela.
fn arrow(pad: &PadState) -> Option<(PadButton, u16)> {
    [
        (PadButton::Left, 0x25),
        (PadButton::Up, 0x26),
        (PadButton::Right, 0x27),
        (PadButton::Down, 0x28),
    ]
    .into_iter()
    .find(|&(button, _)| pad.holds(button))
}

impl Hub {
    /// Liga ou desliga o modo. Ao ligar, o HUB sai da frente.
    pub(super) fn toggle_tv(&mut self, cx: &mut Context<Self>) {
        self.tv.on = !self.tv.on;
        if self.tv.on {
            self.close(cx);
        } else {
            self.sync_tv(cx);
            self.refresh(cx);
        }
    }

    /// Acompanha o controle: setas, rolagem e o cursor.
    pub(super) fn sync_tv(&mut self, cx: &mut Context<Self>) {
        // Com Guide apertado, é um atalho em andamento.
        let active = self.tv.on
            && !self.showing()
            && self.recording.is_none()
            && !self.pad.holds(PadButton::Guide);
        self.sync_arrow(active, cx);
        self.sync_scroll(active, cx);
        self.sync_auto_cursor(active, cx);
    }

    fn sync_arrow(&mut self, active: bool, cx: &mut Context<Self>) {
        let Some((button, key)) = arrow(&self.pad).filter(|_| active) else {
            self.tv.arrow = None;
            return;
        };
        if self
            .tv
            .arrow
            .as_ref()
            .is_some_and(|(held, _)| *held == button)
        {
            return;
        }
        self.system.tap(key, &[]);
        let repeat = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REPEAT_AFTER).await;
            while this.update(cx, |this, _| this.system.tap(key, &[])).is_ok() {
                cx.background_executor().timer(REPEAT_EVERY).await;
            }
        });
        self.tv.arrow = Some((button, repeat));
    }

    fn sync_scroll(&mut self, active: bool, cx: &mut Context<Self>) {
        let resting = pointer::scroll(self.pad.left.y, 1., pointer::DEFAULT_SCROLL_SPEED) == 0.;
        if !active || resting {
            self.tv.scrolling = None;
        } else if self.tv.scrolling.is_none() {
            self.tv.scrolling = Some(cx.spawn(async move |this, cx| {
                // A fração que ainda não deu uma unidade inteira da roda.
                let mut remainder = 0.;
                loop {
                    cx.background_executor().timer(TICK).await;
                    let scrolled = this.update(cx, |this, cx| {
                        let speed = Settings::preferences(cx).scroll_speed;
                        remainder += pointer::scroll(this.pad.left.y, TICK.as_secs_f32(), speed);
                        let whole = remainder as i32;
                        if whole != 0 {
                            remainder -= whole as f32;
                            this.system.scroll(whole);
                        }
                    });
                    if scrolled.is_err() {
                        break;
                    }
                }
            }));
        }
    }

    fn sync_auto_cursor(&mut self, active: bool, cx: &mut Context<Self>) {
        if !active {
            self.tv.hiding = None;
            self.show_auto_cursor(false);
            return;
        }
        // Um clique em andamento (arrastar) também o mantém.
        let clicking = self.tv.cursor && self.clicking.contains(&true);
        if clicking || pointer::moves(self.pad.right.x, self.pad.right.y) {
            self.tv.hiding = None;
            self.show_auto_cursor(true);
        } else if self.tv.cursor && self.tv.hiding.is_none() {
            self.tv.hiding = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LINGER).await;
                // A falha só ocorre se o HUB já foi destruído.
                let _ = this.update(cx, |this, _| {
                    this.tv.hiding = None;
                    this.show_auto_cursor(false);
                });
            }));
        }
    }

    fn show_auto_cursor(&mut self, visible: bool) {
        if self.tv.cursor != visible {
            self.tv.cursor = visible;
            self.system.controller_cursor(self.cursor_visible());
            self.sync_clicks();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_directional_pad_becomes_the_arrow_keys() {
        let pad = |held: &[PadButton]| PadState {
            held: held.to_vec(),
            ..PadState::default()
        };
        assert_eq!(arrow(&pad(&[PadButton::Up])), Some((PadButton::Up, 0x26)));
        assert_eq!(
            arrow(&pad(&[PadButton::A, PadButton::Down])),
            Some((PadButton::Down, 0x28))
        );
        assert_eq!(arrow(&pad(&[PadButton::A])), None);
    }
}
