//! Janela principal: barra de título, navegação e painel da página atual.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, App, AppContext as _, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, WindowControlArea,
    div, ease_out_quint, prelude::FluentBuilder as _, px,
};
use raw_window_handle::RawWindowHandle;
use wc_core::{
    AppRequest, Autostart, CloseBehavior, LanguagePreference, NavigationStyle, Preferences,
    ThemePreference, Tray, TrayLabels, WindowId,
};

mod desktop;
mod game_bar;
mod navigation;

pub(crate) use desktop::*;

use crate::{
    DesktopLink,
    actions::{DismissMenu, KEY_CONTEXT},
    assets::IconName,
    components::{
        SIDEBAR_WIDTH, TITLE_BAR_HEIGHT, icon, menu, menu_item, nav_tab, popover, sidebar_item,
        title_bar_button, window_controls,
    },
    hub::{Hub, OpenSettings},
    i18n::{Language, Strings},
    pages::{BackupsPage, ControlsPage, Page, ScreenshotsPage, SettingsPage, UtilitiesPage},
    settings::Settings,
    theme::Palette,
};

/// "Segoe UI Variable" acompanha o Windows 11.
pub const FONT_FAMILY: &str = "Segoe UI Variable Text";
const PAGE_FADE: Duration = Duration::from_millis(160);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    Theme,
    Language,
}

pub struct Shell {
    page: Page,
    controls_page: Entity<ControlsPage>,
    screenshots_page: Entity<ScreenshotsPage>,
    backups_page: Entity<BackupsPage>,
    utilities_page: Entity<UtilitiesPage>,
    settings_page: Entity<SettingsPage>,
    open_menu: Option<Menu>,
    focus: FocusHandle,
    /// A bandeja e a janela que ela recolhe; `None` se faltar uma das duas.
    tray: Option<(Box<dyn Tray>, WindowId)>,
    _request_task: Task<()>,
    _subscriptions: [Subscription; 5],
    /// Os pedidos do HUB.
    _hub: Option<Subscription>,
}

impl Shell {
    pub fn new(
        desktop: DesktopLink,
        autostart: Box<dyn Autostart>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // A primeira página é a última que o usuário deixou aberta.
        let start_page = Page::from_preference(Settings::preferences(cx).last_page);

        let focus = cx.focus_handle();
        // O `Esc` só chega a elementos na cadeia de foco.
        window.focus(&focus, cx);

        // Acompanha a troca de tema do Windows enquanto o app está aberto.
        let appearance = cx.observe_window_appearance(window, |_, _, cx| cx.notify());

        // O usuário pode ter mudado a inicialização pelo Gerenciador de Tarefas.
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            let focused = window.is_window_active();
            this.controls_page
                .update(cx, |page, cx| page.set_focused(focused, cx));
            if window.is_window_active() && this.page == Page::Screenshots {
                this.screenshots_page
                    .update(cx, |page, cx| page.refresh(cx));
            }
            if window.is_window_active() && this.page == Page::Settings {
                this.reload_settings(cx);
                // A Game Bar pode ter sido mudada nas Configurações do Windows.
                this.settings_page.update(cx, |_, cx| cx.notify());
            }
        });

        let shell = cx.weak_entity();
        let visibility = window.observe_window_visibility(move |visibility, _, cx| {
            if !visibility.is_visible() {
                // A falha só ocorre se a janela já foi destruída.
                let _ = shell.update(cx, |this, cx| {
                    // Sem janela na tela, não há por que ler o controle.
                    this.controls_page.update(cx, |page, _| page.pause());
                    this.screenshots_page
                        .update(cx, |page, cx| page.release(cx));
                    this.settings_page
                        .update(cx, |page, cx| page.stop_recording(cx));
                    this.minimize_to_tray(cx);
                });
            }
        });

        // Minimizada, a janela segue maximizada ou não; só a posição de restauração
        // é guardada, nunca a da barra de tarefas.
        let bounds = cx.observe_window_bounds(window, |_, window, cx| {
            if let Some(placement) = crate::placement(window) {
                Settings::set_window_placement(placement, cx);
            }
        });

        let settings = cx.observe_global::<Settings>(|this, cx| this.sync_tray_labels(cx));

        // Devolver `false` mantém a janela, apenas escondida.
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            shell
                .update(cx, |this, cx| {
                    let hidden = this.close_to_tray(cx);
                    if !hidden {
                        cx.quit();
                    }
                    !hidden
                })
                .unwrap_or(true)
        });

        // Sem o identificador não há como esconder a janela; fechar a encerra.
        let DesktopLink {
            controllers,
            controller_changes,
            screen,
            utilities,
            backups,
            clock,
            requests,
            tray,
            ..
        } = desktop;
        let tray = tray.zip(native_window(window));
        // Dorme até chegar um pedido de fora da janela.
        let request_task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(request) = requests.recv().await {
                if this
                    .update_in(cx, |this, window, cx| this.answer(request, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        });

        let hub = Hub::global(cx).map(|hub| {
            cx.subscribe_in(&hub, window, |this, _, _: &OpenSettings, window, cx| {
                this.answer(AppRequest::Open, window, cx);
                this.show(Page::Settings, window, cx);
            })
        });

        let shell = Self {
            page: start_page,
            controls_page: cx.new(|cx| ControlsPage::new(controllers, controller_changes, cx)),
            screenshots_page: cx.new(|_| ScreenshotsPage::new(screen)),
            // Criada já na abertura: é ela que roda os backups no intervalo.
            backups_page: cx.new(|cx| BackupsPage::new(backups, clock, cx)),
            utilities_page: cx.new(|cx| UtilitiesPage::new(utilities, cx)),
            settings_page: cx.new(|cx| SettingsPage::new(autostart, cx)),
            open_menu: None,
            focus,
            tray,
            _request_task: request_task,
            _subscriptions: [appearance, activation, visibility, bounds, settings],
            _hub: hub,
        };
        shell.sync_tray_labels(cx);
        if shell.page == Page::Backups {
            shell.backups_page.update(cx, |page, cx| page.open(cx));
        }
        if shell.page == Page::Screenshots {
            shell
                .screenshots_page
                .update(cx, |page, cx| page.refresh(cx));
        }
        shell
    }

    fn show(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != page {
            // Um campo de texto que saiu da tela não pode ficar com o foco, ou o
            // `Esc` deixa de chegar.
            window.focus(&self.focus, cx);
            self.controls_page.update(cx, |page, _| page.pause());
            self.screenshots_page
                .update(cx, |page, cx| page.release(cx));
            self.settings_page
                .update(cx, |page, cx| page.stop_recording(cx));
            self.utilities_page.update(cx, |page, cx| page.dismiss(cx));
            self.backups_page
                .update(cx, |page, cx| page.close_dialog(cx));
            if page == Page::Backups {
                self.backups_page.update(cx, |page, cx| page.open(cx));
            }
            if page == Page::Settings {
                self.settings_page.update(cx, |page, cx| page.open(cx));
            }
            if page == Page::Utilities {
                self.utilities_page.update(cx, |page, cx| page.open(cx));
            }
            if page == Page::Screenshots {
                self.screenshots_page
                    .update(cx, |page, cx| page.refresh(cx));
            }
        }
        if self.page != page || self.open_menu.is_some() {
            self.page = page;
            Settings::set_last_page(page.preference(), cx);
            self.open_menu = None;
            cx.notify();
        }
    }

    fn reload_settings(&self, cx: &mut Context<Self>) {
        self.settings_page.update(cx, |page, cx| page.reload(cx));
    }

    /// `Esc` fecha o que estiver por cima: o menu e, sem menu, a lista aberta em
    /// Configurações.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_menu.is_some() {
            self.close_menu(cx);
        } else {
            if self.page == Page::Settings {
                self.settings_page
                    .update(cx, |page, cx| page.close_menu(cx));
            }
            if self.page == Page::Controls {
                self.controls_page.update(cx, |page, cx| page.dismiss(cx));
            }
            if self.page == Page::Screenshots {
                self.screenshots_page
                    .update(cx, |page, cx| page.close_viewer(cx));
            }
            if self.page == Page::Utilities {
                self.utilities_page.update(cx, |page, cx| page.dismiss(cx));
            }
            if self.page == Page::Backups {
                self.backups_page
                    .update(cx, |page, cx| page.close_dialog(cx));
            }
            // Sai do campo de busca.
            window.focus(&self.focus, cx);
        }
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Settings::palette(window.appearance(), cx);
        let strings = Settings::strings(cx);
        let top_navigation = Settings::preferences(cx).navigation == NavigationStyle::Top;

        // Um identificador por página reinicia a transição a cada navegação.
        let page = div()
            .size_full()
            .child(self.page.render(
                &self.controls_page,
                &self.screenshots_page,
                &self.backups_page,
                &self.utilities_page,
                &self.settings_page,
            ))
            .with_animation(
                self.page.id(),
                Animation::new(PAGE_FADE).with_easing(ease_out_quint()),
                |page, progress| page.opacity(progress),
            );

        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &DismissMenu, window, cx| this.dismiss(window, cx)))
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.background)
            .text_color(colors.text)
            .text_size(px(13.))
            .font_family(FONT_FAMILY)
            .child(self.render_title_bar(strings, colors, window, cx))
            .when(top_navigation, |root| {
                root.child(self.render_top_nav(strings, colors, cx))
            })
            .children(self.render_game_bar_notice(strings, colors, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(!top_navigation, |body| {
                        body.child(self.render_sidebar(strings, colors, cx))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(top_navigation, |card| card.ml(px(8.)))
                            .mr(px(8.))
                            .mb(px(8.))
                            .overflow_hidden()
                            .rounded(px(14.))
                            .border_1()
                            .border_color(colors.border)
                            .bg(colors.surface)
                            .child(page),
                    ),
            )
    }
}
