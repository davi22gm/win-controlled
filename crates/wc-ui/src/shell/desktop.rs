//! A bandeja do sistema e os pedidos feitos de fora da janela.

use super::*;

impl Shell {
    /// O menu do ícone acompanha o idioma escolhido.
    pub(super) fn sync_tray_labels(&self, cx: &App) {
        if let Some((tray, _)) = &self.tray {
            let strings = Settings::strings(cx);
            tray.set_labels(TrayLabels {
                open: strings.tray_open,
                quit: strings.tray_quit,
            });
        }
    }

    /// Recolhe para a bandeja uma janela que acabou de ser minimizada.
    pub(super) fn minimize_to_tray(&self, cx: &App) {
        if let Some((tray, window)) = &self.tray
            && hides_on_minimize(Settings::preferences(cx), tray.is_available())
            && tray.is_minimized(*window)
        {
            tray.hide_window(*window);
        }
    }

    /// Esconde a janela em vez de fechá-la, se for essa a escolha do usuário.
    /// Devolve verdadeiro quando a escondeu.
    pub(super) fn close_to_tray(&self, cx: &App) -> bool {
        let Some((tray, window)) = &self.tray else {
            return false;
        };
        let hide = hides_on_close(Settings::preferences(cx), tray.is_available());
        if hide {
            tray.hide_window(*window);
        }
        hide
    }

    pub(super) fn answer(
        &mut self,
        request: AppRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match request {
            AppRequest::Open => {
                // Só a bandeja esconde a janela; sem ela, ativar já basta, mesmo
                // com a janela minimizada.
                if let Some((tray, id)) = &self.tray {
                    tray.show_window(*id);
                }
                window.activate_window();
            }
            AppRequest::Quit => cx.quit(),
        }
    }
}

/// O identificador da janela no Windows.
pub(crate) fn native_window(window: &Window) -> Option<WindowId> {
    // `Window` tem um método próprio de mesmo nome, com outro propósito.
    match raw_window_handle::HasWindowHandle::window_handle(window) {
        Ok(handle) => match handle.as_raw() {
            RawWindowHandle::Win32(handle) => Some(WindowId(handle.hwnd.get())),
            _ => None,
        },
        Err(error) => {
            wc_core::log!("identificador da janela indisponível: {error}");
            None
        }
    }
}

/// Sem o ícone na bandeja a janela nunca é escondida: não haveria como trazê-la
/// de volta.
pub(super) fn hides_on_minimize(preferences: &Preferences, tray_available: bool) -> bool {
    tray_available && preferences.minimize_to_tray
}

pub(super) fn hides_on_close(preferences: &Preferences, tray_available: bool) -> bool {
    tray_available && preferences.close_behavior == CloseBehavior::Tray
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_default_the_window_goes_to_the_tray() {
        let preferences = Preferences::default();

        assert!(hides_on_minimize(&preferences, true));
        assert!(hides_on_close(&preferences, true));
    }

    #[test]
    fn the_user_can_keep_the_window_or_quit() {
        let preferences = Preferences {
            minimize_to_tray: false,
            close_behavior: CloseBehavior::Quit,
            ..Preferences::default()
        };

        assert!(!hides_on_minimize(&preferences, true));
        assert!(!hides_on_close(&preferences, true));
    }

    #[test]
    fn without_the_tray_icon_the_window_is_never_hidden() {
        let preferences = Preferences::default();

        assert!(!hides_on_minimize(&preferences, false));
        assert!(!hides_on_close(&preferences, false));
    }
}
