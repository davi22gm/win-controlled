//! Página de configurações: à esquerda a busca e a lista de seções, à direita o
//! conteúdo da seção escolhida.

use gpui::{
    AppContext as _, ClickEvent, Context, Div, Entity, HighlightStyle, InteractiveElement as _,
    IntoElement, ParentElement as _, PathPromptOptions, Render, StatefulInteractiveElement as _,
    Styled as _, StyledText, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use wc_core::{
    Autostart, CloseBehavior, NavigationStyle, Preferences, backup,
    hub::{Binding, HubAction},
    pointer::{MAX_SCROLL_SPEED, MIN_SCROLL_SPEED, step_scroll_speed},
    windows::MAX_COLUMNS,
};

use super::{
    scaffold,
    search::{matches, ranges},
};
use crate::{
    assets::IconName,
    components::{
        ButtonStyle, ScrollbarState, TextInput, TextInputEvent, button, icon, menu, menu_choice,
        popover, row_icon_button, scroll_area, select, switch,
    },
    files,
    hub::{Hub, shortcuts},
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

/// Largura da caixa de seleção de uma opção.
const SELECT_WIDTH: f32 = 250.;
const OPTIONS_WIDTH: f32 = 330.;
/// Largura da coluna com a busca e a lista de seções.
const LIST_WIDTH: f32 = 220.;

/// As seções da lista, na ordem em que aparecem.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Section {
    #[default]
    General,
    Shortcuts,
    Hub,
    Storage,
}

impl Section {
    const ALL: [Self; 4] = [Self::General, Self::Shortcuts, Self::Hub, Self::Storage];

    const fn id(self) -> &'static str {
        match self {
            Self::General => "settings-general",
            Self::Shortcuts => "settings-shortcuts",
            Self::Hub => "settings-hub",
            Self::Storage => "settings-storage",
        }
    }

    const fn icon(self) -> IconName {
        match self {
            Self::General => IconName::Settings,
            Self::Shortcuts => IconName::Keyboard,
            Self::Hub => IconName::Controller,
            Self::Storage => IconName::Folder,
        }
    }

    const fn title(self, strings: &'static Strings) -> &'static str {
        match self {
            Self::General => strings.settings_general,
            Self::Shortcuts => strings.nav_shortcuts,
            Self::Hub => strings.settings_hub,
            Self::Storage => strings.bk_settings_storage,
        }
    }

    /// Os textos de dentro da seção, que a busca também percorre. Uma opção nova
    /// precisa entrar aqui.
    fn contents(self, strings: &'static Strings) -> Vec<&'static str> {
        match self {
            Self::General => vec![
                strings.autostart_title,
                strings.autostart_body,
                strings.start_minimized_title,
                strings.start_minimized_body,
                strings.minimize_to_tray_title,
                strings.minimize_to_tray_body,
                strings.navigation_title,
                strings.navigation_body,
                strings.navigation_sidebar,
                strings.navigation_top,
                strings.close_behavior_title,
                strings.close_behavior_body,
                strings.close_to_tray,
                strings.close_quit,
                strings.backup_title,
                strings.backup_body,
                strings.transfer_export,
                strings.transfer_import,
            ],
            Self::Shortcuts => vec![
                strings.shortcuts_subtitle,
                strings.shortcut_hub,
                strings.shortcut_keyboard,
                strings.shortcut_cursor,
                strings.shortcut_grid,
                strings.shortcut_mixer,
                strings.shortcut_volume_up,
                strings.shortcut_volume_down,
                strings.shortcut_app_volume_up,
                strings.shortcut_app_volume_down,
                strings.shortcut_close_app,
                strings.shortcut_switch_app,
                strings.shortcut_primary,
                strings.shortcut_secondary,
                strings.game_bar_title,
                strings.game_bar_body,
            ],
            Self::Hub => vec![
                strings.hub_columns_title,
                strings.hub_columns_body,
                strings.scroll_speed_title,
                strings.scroll_speed_body,
                strings.recents_title,
                strings.recents_body,
                strings.fallback_title,
                strings.fallback_body,
            ],
            Self::Storage => vec![
                strings.bk_storage_dir_title,
                strings.bk_storage_dir_body,
                strings.shots_folder_title,
                strings.shots_folder_body,
            ],
        }
    }
}

/// As seções cujo nome ou conteúdo tem o que foi buscado.
fn found(query: &str, strings: &'static Strings) -> Vec<Section> {
    Section::ALL
        .into_iter()
        .filter(|section| {
            let mut texts = section.contents(strings);
            texts.push(section.title(strings));
            matches(query, &texts)
        })
        .collect()
}

/// A seção mostrada: a escolhida, se a busca a mantém na lista; senão, a primeira
/// encontrada.
fn shown(chosen: Section, found: &[Section]) -> Option<Section> {
    found
        .contains(&chosen)
        .then_some(chosen)
        .or_else(|| found.first().copied())
}

/// Situação da inicialização automática mostrada na tela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AutostartState {
    /// Sempre o que o sistema informa, e não o que foi pedido.
    enabled: bool,
    /// A última leitura ou alteração falhou.
    failed: bool,
}

impl AutostartState {
    fn read(autostart: &dyn Autostart) -> Self {
        match autostart.is_enabled() {
            Ok(enabled) => Self {
                enabled,
                failed: false,
            },
            Err(error) => {
                wc_core::log!("não foi possível ler a inicialização automática: {error}");
                Self {
                    enabled: false,
                    failed: true,
                }
            }
        }
    }

    fn toggle(self, autostart: &dyn Autostart) -> Self {
        let changed = autostart.set_enabled(!self.enabled).inspect_err(|error| {
            wc_core::log!("não foi possível alterar a inicialização automática: {error}");
        });
        let current = Self::read(autostart);
        Self {
            failed: current.failed || changed.is_err(),
            ..current
        }
    }
}

/// Animação de um interruptor.
#[derive(Debug, Clone, Copy, Default)]
struct Flips {
    /// Cliques no interruptor; cada um reinicia a animação.
    count: usize,
    /// Falso ao reabrir a página, para o movimento não se repetir.
    animate: bool,
}

impl Flips {
    fn flip(&mut self) {
        self.count += 1;
        self.animate = true;
    }

    fn animation(self) -> Option<usize> {
        self.animate.then_some(self.count)
    }
}

pub struct SettingsPage {
    autostart: Box<dyn Autostart>,
    state: AutostartState,
    autostart_flips: Flips,
    minimized_flips: Flips,
    tray_flips: Flips,
    fallback_flips: Flips,
    recents_flips: Flips,
    game_bar_flips: Flips,
    /// A última mudança da Game Bar falhou.
    game_bar_failed: bool,
    /// A lista do comportamento ao fechar está aberta.
    choosing_close: bool,
    choosing_navigation: bool,
    /// Configurações lidas de um arquivo, à espera de confirmação.
    importing: Option<Preferences>,
    /// O resultado da última exportação ou importação.
    backup_notice: Option<fn(&Strings) -> &'static str>,
    scroll: ScrollbarState,
    section: Section,
    search: Entity<TextInput>,
    _search: Subscription,
}

impl SettingsPage {
    pub fn new(autostart: Box<dyn Autostart>, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::new(|strings| strings.settings_search, cx));
        // A opção com a lista aberta pode sair da tela.
        let searching = cx.subscribe(&search, |this, _, _: &TextInputEvent, cx| {
            this.close_menu(cx);
            cx.notify();
        });
        let state = AutostartState::read(autostart.as_ref());
        if let Some(hub) = Hub::global(cx) {
            cx.observe(&hub, |_, _, cx| cx.notify()).detach();
        }
        Self {
            autostart,
            state,
            autostart_flips: Flips::default(),
            minimized_flips: Flips::default(),
            tray_flips: Flips::default(),
            fallback_flips: Flips::default(),
            recents_flips: Flips::default(),
            game_bar_flips: Flips::default(),
            game_bar_failed: false,
            choosing_close: false,
            choosing_navigation: false,
            importing: None,
            backup_notice: None,
            scroll: ScrollbarState::default(),
            section: Section::default(),
            search,
            _search: searching,
        }
    }

    /// Chamada ao entrar na página: começa em App, sem busca.
    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.section = Section::default();
        self.importing = None;
        self.backup_notice = None;
        self.search.update(cx, |search, cx| search.clear(cx));
        self.reload(cx);
        cx.notify();
    }

    /// O que está escrito na busca.
    fn query(&self, cx: &Context<Self>) -> String {
        self.search.read(cx).content().to_string()
    }

    /// Desiste de esperar uma tecla de atalho.
    pub fn stop_recording(&self, cx: &mut Context<Self>) {
        if let Some(hub) = Hub::global(cx)
            && hub.read(cx).recording().is_some()
        {
            hub.update(cx, |hub, cx| hub.record(None, cx));
        }
    }

    fn choose_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.stop_recording(cx);
        if self.section != section {
            self.section = section;
            // Cada seção começa do topo.
            self.scroll = ScrollbarState::default();
            // Para os interruptores não repetirem o movimento ao voltar.
            self.reload(cx);
            cx.notify();
        }
    }

    /// Relê o sistema, que pode ter sido alterado por fora do app.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.autostart_flips.animate = false;
        self.minimized_flips.animate = false;
        self.tray_flips.animate = false;
        self.fallback_flips.animate = false;
        self.recents_flips.animate = false;
        self.game_bar_flips.animate = false;
        self.close_menu(cx);
        let state = AutostartState::read(self.autostart.as_ref());
        if self.state != state {
            self.state = state;
            cx.notify();
        }
    }

    fn toggle_autostart(&mut self, cx: &mut Context<Self>) {
        let state = self.state.toggle(self.autostart.as_ref());
        if state.enabled != self.state.enabled {
            self.autostart_flips.flip();
        } else {
            self.autostart_flips.animate = false;
        }
        self.state = state;
        cx.notify();
    }

    fn toggle_start_minimized(&mut self, cx: &mut Context<Self>) {
        // Desligado, o interruptor não responde; a checagem cobre uma troca de
        // estado entre o desenho e o clique.
        if !self.state.enabled {
            return;
        }
        self.minimized_flips.flip();
        let minimized = !Settings::preferences(cx).start_minimized;
        Settings::set_start_minimized(minimized, cx);
        cx.notify();
    }

    /// Fecha a lista aberta, se houver uma.
    pub fn close_menu(&mut self, cx: &mut Context<Self>) {
        let closed = std::mem::take(&mut self.choosing_close);
        let closed = std::mem::take(&mut self.choosing_navigation) || closed;
        if closed {
            cx.notify();
        }
    }

    fn export_settings(&mut self, cx: &mut Context<Self>) {
        let text = backup::encode_settings(Settings::preferences(cx));
        let saving = files::save("WinControlled-configuracoes.toml".into(), text, cx);
        self.importing = None;
        self.backup_notice = None;
        cx.spawn(async move |this, cx| {
            let Some(result) = saving.await else { return };
            if let Err(error) = &result {
                wc_core::log!("não foi possível exportar as configurações: {error}");
            }
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                this.backup_notice = Some(if result.is_ok() {
                    |strings| strings.transfer_exported
                } else {
                    |strings| strings.transfer_export_error
                });
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Lê o arquivo; nada muda até a confirmação.
    fn import_settings(&mut self, cx: &mut Context<Self>) {
        let opening = files::open(cx);
        self.importing = None;
        self.backup_notice = None;
        cx.spawn(async move |this, cx| {
            let Some(result) = opening.await else { return };
            let result = result.and_then(|text| backup::decode_settings(&text));
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(preferences) => this.importing = Some(preferences),
                    Err(error) => {
                        wc_core::log!("não foi possível importar as configurações: {error}");
                        this.backup_notice = Some(|strings| strings.transfer_import_error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_import(&mut self, accepted: bool, cx: &mut Context<Self>) {
        if let Some(preferences) = self.importing.take()
            && accepted
        {
            Settings::import(preferences, cx);
            self.backup_notice = Some(|strings| strings.backup_done);
        }
        cx.notify();
    }

    fn render_backup(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let buttons = if self.importing.is_some() {
            [
                button(
                    "backup-confirm",
                    strings.backup_confirm,
                    ButtonStyle::Danger,
                    true,
                    colors,
                    cx.listener(|this, _, _, cx| this.finish_import(true, cx)),
                )
                .into_any_element(),
                button(
                    "backup-cancel",
                    strings.config_cancel,
                    ButtonStyle::Secondary,
                    true,
                    colors,
                    cx.listener(|this, _, _, cx| this.finish_import(false, cx)),
                )
                .into_any_element(),
            ]
        } else {
            [
                button(
                    "backup-export",
                    strings.transfer_export,
                    ButtonStyle::Secondary,
                    true,
                    colors,
                    cx.listener(|this, _, _, cx| this.export_settings(cx)),
                )
                .into_any_element(),
                button(
                    "backup-import",
                    strings.transfer_import,
                    ButtonStyle::Secondary,
                    true,
                    colors,
                    cx.listener(|this, _, _, cx| this.import_settings(cx)),
                )
                .into_any_element(),
            ]
        };
        let message = if self.importing.is_some() {
            Some(strings.backup_warning)
        } else {
            self.backup_notice.map(|notice| notice(strings))
        };
        setting_row(
            strings.backup_title,
            strings.backup_body,
            message,
            &self.query(cx),
            &[strings.transfer_export, strings.transfer_import],
            colors,
            div().flex().flex_none().gap(px(8.)).children(buttons),
        )
    }

    fn render_hub(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let columns = Settings::preferences(cx).hub_columns.clamp(1, MAX_COLUMNS);
        let change = |id: &'static str, label: &'static str, enabled, next: u8| {
            move |cx: &mut Context<Self>| {
                button(
                    id,
                    label,
                    ButtonStyle::Secondary,
                    enabled,
                    colors,
                    cx.listener(move |_, _, _, cx| {
                        Settings::set_hub_columns(next, cx);
                        cx.notify();
                    }),
                )
                .into_any_element()
            }
        };
        let less = change(
            "hub-columns-less",
            "−",
            columns > 1,
            columns.saturating_sub(1),
        )(cx);
        let more = change("hub-columns-more", "+", columns < MAX_COLUMNS, columns + 1)(cx);
        let control = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .child(less)
            .child(
                div()
                    .w(px(24.))
                    .flex()
                    .justify_center()
                    .child(columns.to_string()),
            )
            .child(more);
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .pr(px(10.))
            .child(setting_row(
                strings.hub_columns_title,
                strings.hub_columns_body,
                None,
                &self.query(cx),
                &[],
                colors,
                control,
            ))
            .child(self.render_scroll_speed(strings, colors, cx))
            .child(self.render_recents(strings, colors, cx))
            .child(self.render_fallback(strings, colors, cx))
    }

    fn render_scroll_speed(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let speed = Settings::preferences(cx)
            .scroll_speed
            .clamp(MIN_SCROLL_SPEED, MAX_SCROLL_SPEED);
        let change = |id: &'static str, label: &'static str, faster: bool| {
            let next = step_scroll_speed(speed, faster);
            button(
                id,
                label,
                ButtonStyle::Secondary,
                next != speed,
                colors,
                cx.listener(move |_, _, _, cx| {
                    Settings::set_scroll_speed(next, cx);
                    cx.notify();
                }),
            )
        };
        let slower = change("scroll-speed-less", "−", false);
        let faster = change("scroll-speed-more", "+", true);
        let control = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .child(slower)
            .child(
                div()
                    .w(px(44.))
                    .flex()
                    .justify_center()
                    .child(format!("{speed}%")),
            )
            .child(faster);
        setting_row(
            strings.scroll_speed_title,
            strings.scroll_speed_body,
            None,
            &self.query(cx),
            &[],
            colors,
            control,
        )
    }

    fn choose_shots_folder(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let folder = match chosen.await {
                Ok(Ok(paths)) => paths.and_then(|paths| paths.into_iter().next()),
                Ok(Err(error)) => {
                    wc_core::log!("não foi possível escolher a pasta: {error}");
                    None
                }
                Err(_) => None,
            };
            let Some(folder) = folder else { return };
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |_, cx| {
                Settings::set_screenshots_dir(Some(folder), cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn render_shots_folder(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen = Settings::preferences(cx).screenshots_dir.clone();
        let shown = chosen.as_ref().map_or_else(
            || strings.shots_folder_default.to_string(),
            |folder| folder.to_string_lossy().into_owned(),
        );
        let choose = button(
            "shots-folder-choose",
            strings.shots_folder_choose,
            ButtonStyle::Secondary,
            true,
            colors,
            cx.listener(|this, _, _, cx| this.choose_shots_folder(cx)),
        );
        let reset = button(
            "shots-folder-reset",
            strings.shots_folder_reset,
            ButtonStyle::Secondary,
            chosen.is_some(),
            colors,
            cx.listener(|_, _, _, cx| {
                Settings::set_screenshots_dir(None, cx);
                cx.notify();
            }),
        );
        setting_row(
            strings.shots_folder_title,
            // O caminho muda com a escolha; a descrição é ele mesmo.
            strings.shots_folder_body,
            None,
            &self.query(cx),
            &[],
            colors,
            div()
                .flex()
                .flex_none()
                .flex_col()
                .items_end()
                .gap(px(6.))
                .child(
                    div()
                        .max_w(px(320.))
                        .truncate()
                        .text_size(px(12.))
                        .text_color(colors.text_muted)
                        .child(shown),
                )
                .child(div().flex().gap(px(8.)).child(choose).child(reset)),
        )
    }

    fn choose_backup_folder(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let folder = match chosen.await {
                Ok(Ok(paths)) => paths.and_then(|paths| paths.into_iter().next()),
                Ok(Err(error)) => {
                    wc_core::log!("não foi possível escolher a pasta: {error}");
                    None
                }
                Err(_) => None,
            };
            let Some(folder) = folder else { return };
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |_, cx| {
                Settings::set_backup_dir(Some(folder), cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// As pastas: a que um backup novo já traz como destino e a dos prints.
    fn render_storage(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let current = Settings::preferences(cx).backup_dir.clone();
        let shown = current.as_ref().map_or_else(
            || strings.bk_storage_dir_none.to_owned(),
            |folder| folder.to_string_lossy().into_owned(),
        );
        let choose = button(
            "backup-folder-choose",
            strings.bk_choose,
            ButtonStyle::Secondary,
            true,
            colors,
            cx.listener(|this, _, _, cx| this.choose_backup_folder(cx)),
        );
        let clear = button(
            "backup-folder-clear",
            strings.bk_clear,
            ButtonStyle::Secondary,
            current.is_some(),
            colors,
            cx.listener(|_, _, _, cx| {
                Settings::set_backup_dir(None, cx);
                cx.notify();
            }),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .pr(px(10.))
            .child(setting_row(
                strings.bk_storage_dir_title,
                strings.bk_storage_dir_body,
                None,
                &self.query(cx),
                &[],
                colors,
                div()
                    .flex()
                    .flex_none()
                    .flex_col()
                    .items_end()
                    .gap(px(6.))
                    .child(
                        div()
                            .max_w(px(320.))
                            .truncate()
                            .text_size(px(12.))
                            .text_color(colors.text_muted)
                            .child(shown),
                    )
                    .child(div().flex().gap(px(8.)).child(choose).child(clear)),
            ))
            .child(self.render_shots_folder(strings, colors, cx))
    }

    fn render_fallback(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let on = Settings::preferences(cx).app_volume_falls_back;
        let toggle = switch(
            "volume-fallback-switch",
            on,
            true,
            self.fallback_flips.animation(),
            colors,
            cx.listener(move |this, _, _, cx| {
                this.fallback_flips.flip();
                Settings::set_app_volume_falls_back(!on, cx);
                cx.notify();
            }),
        );
        setting_row(
            strings.fallback_title,
            strings.fallback_body,
            None,
            &self.query(cx),
            &[],
            colors,
            div().flex_none().child(toggle),
        )
    }

    fn render_recents(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let preferences = Settings::preferences(cx);
        let (on, empty) = (
            preferences.recent_suggestions,
            preferences.recents.is_empty(),
        );
        let clear = button(
            "recents-clear",
            strings.recents_clear,
            ButtonStyle::Secondary,
            !empty,
            colors,
            cx.listener(|_, _, _, cx| {
                Settings::clear_recents(cx);
                cx.notify();
            }),
        );
        let toggle = switch(
            "recents-switch",
            on,
            true,
            self.recents_flips.animation(),
            colors,
            cx.listener(move |this, _, _, cx| {
                this.recents_flips.flip();
                Settings::set_recent_suggestions(!on, cx);
                cx.notify();
            }),
        );
        setting_row(
            strings.recents_title,
            strings.recents_body,
            None,
            &self.query(cx),
            &[],
            colors,
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(12.))
                .child(clear)
                .child(toggle),
        )
    }

    fn set_game_bar(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(hub) = Hub::global(cx) else {
            return;
        };
        let result = hub.read(cx).system().set_game_bar_button(on);
        if let Err(error) = &result {
            wc_core::log!("não foi possível mudar a Game Bar no controle: {error}");
        }
        self.game_bar_failed = result.is_err();
        if result.is_ok() {
            self.game_bar_flips.flip();
        }
        cx.notify();
    }

    /// A opção do Windows que abre a Game Bar pelo botão do controle.
    fn render_game_bar(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let on = Hub::global(cx).is_some_and(|hub| hub.read(cx).system().game_bar_on_controller());
        let settings = button(
            "game-bar-settings",
            strings.game_bar_settings,
            ButtonStyle::Secondary,
            true,
            colors,
            cx.listener(|_, _, _, cx| cx.open_url("ms-settings:gaming-gamebar")),
        );
        let toggle = switch(
            "game-bar-switch",
            on,
            true,
            self.game_bar_flips.animation(),
            colors,
            cx.listener(move |this, _, _, cx| this.set_game_bar(!on, cx)),
        );
        setting_row(
            strings.game_bar_title,
            strings.game_bar_body,
            self.game_bar_failed.then_some(strings.game_bar_error),
            &self.query(cx),
            &[],
            colors,
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(12.))
                .child(settings)
                .child(toggle),
        )
    }

    /// Uma tabela: cada ação do HUB numa linha, com as colunas da tecla primária
    /// e da secundária.
    fn render_shortcuts(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let query = self.query(cx);
        let recording = Hub::global(cx).and_then(|hub| hub.read(cx).recording());
        let keys_by_action = Settings::preferences(cx).shortcuts.clone();

        let heading = |label: &'static str| {
            div()
                .text_size(px(11.5))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(colors.text_muted)
                .child(label)
        };
        let header = table_row()
            .py(px(9.))
            .bg(colors.surface)
            .child(heading(strings.shortcut_action).flex_1().min_w_0())
            .child(heading(strings.shortcut_primary).w(px(KEY_COLUMN)))
            .child(heading(strings.shortcut_secondary).w(px(KEY_COLUMN)));

        let rows: Vec<Div> = HubAction::ALL
            .into_iter()
            .enumerate()
            .map(|(row, action)| {
                let title = shortcuts::title(action, strings);
                let body = match action {
                    HubAction::Hub => strings.shortcut_hub_body,
                    HubAction::Keyboard => strings.shortcut_keyboard_body,
                    HubAction::Cursor => strings.shortcut_cursor_body,
                    HubAction::Grid => strings.shortcut_grid_body,
                    HubAction::Mixer => strings.shortcut_mixer_body,
                    HubAction::VolumeUp => strings.shortcut_volume_up_body,
                    HubAction::VolumeDown => strings.shortcut_volume_down_body,
                    HubAction::AppVolumeUp => strings.shortcut_app_volume_up_body,
                    HubAction::AppVolumeDown => strings.shortcut_app_volume_down_body,
                    HubAction::CloseApp => strings.shortcut_close_app_body,
                    HubAction::SwitchApp => strings.shortcut_switch_app_body,
                };
                let slots = keys_by_action.slots(action);
                let keys = [(false, &slots.primary), (true, &slots.secondary)].map(
                    |(secondary, binding)| {
                        let id = row * 2 + usize::from(secondary);
                        let waiting = recording == Some((action, secondary));
                        let empty = binding.is_empty();
                        let label = if waiting {
                            strings.shortcut_press.to_string()
                        } else if empty {
                            strings.shortcut_none.to_string()
                        } else {
                            binding.label()
                        };
                        let field = div()
                            .id(("shortcut", id))
                            .flex_1()
                            .min_w_0()
                            .h(px(34.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(if waiting {
                                colors.accent
                            } else {
                                colors.border
                            })
                            .bg(colors.surface)
                            .cursor_pointer()
                            .hover(|style| style.bg(colors.hover))
                            .when(empty && !waiting, |field| {
                                field.text_color(colors.text_muted)
                            })
                            .when(waiting, |field| {
                                field.bg(colors.accent).text_color(colors.on_accent)
                            })
                            .on_click(cx.listener(move |_, _, _, cx| {
                                let target = (!waiting).then_some((action, secondary));
                                if let Some(hub) = Hub::global(cx) {
                                    hub.update(cx, |hub, cx| hub.record(target, cx));
                                }
                            }))
                            .child(div().truncate().child(label));
                        let clear = row_icon_button(
                            ("shortcut-clear", id),
                            IconName::Close,
                            strings.shortcut_clear,
                            !empty,
                            colors,
                            cx.listener(move |_, _, _, cx| {
                                Settings::set_shortcut(action, secondary, Binding::default(), cx);
                                cx.notify();
                            }),
                        );
                        div()
                            .w(px(KEY_COLUMN))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(field)
                            .child(clear)
                    },
                );
                table_row()
                    .py(px(12.))
                    .border_t_1()
                    .border_color(colors.border)
                    .when(is_found(&query, &[title, body], &[]), |line| {
                        line.bg(colors.selected)
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(highlighted(title, &query, colors)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(colors.text_muted)
                                    .child(highlighted(body, &query, colors)),
                            ),
                    )
                    .children(keys)
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .pr(px(10.))
            .child(div().text_color(colors.text_muted).child(highlighted(
                strings.shortcuts_subtitle,
                &query,
                colors,
            )))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.raised)
                    .overflow_hidden()
                    .child(header)
                    .children(rows),
            )
            .child(self.render_game_bar(strings, colors, cx))
    }

    fn toggle_navigation_menu(&mut self, cx: &mut Context<Self>) {
        self.choosing_navigation = !self.choosing_navigation;
        self.choosing_close = false;
        cx.notify();
    }

    fn choose_navigation(&mut self, navigation: NavigationStyle, cx: &mut Context<Self>) {
        Settings::set_navigation(navigation, cx);
        self.close_menu(cx);
    }

    fn render_navigation(
        &self,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let current = Settings::preferences(cx).navigation;
        let label = match current {
            NavigationStyle::Sidebar => strings.navigation_sidebar,
            NavigationStyle::Top => strings.navigation_top,
        };
        let trigger = select(
            "navigation-style",
            label.into(),
            self.choosing_navigation,
            colors,
            cx.listener(|this, _, _, cx| this.toggle_navigation_menu(cx)),
        );
        let list = self.choosing_navigation.then(|| {
            let options = [
                (
                    "navigation-sidebar",
                    NavigationStyle::Sidebar,
                    strings.navigation_sidebar,
                ),
                (
                    "navigation-top",
                    NavigationStyle::Top,
                    strings.navigation_top,
                ),
            ];
            let items = options.map(|(id, navigation, label)| {
                menu_choice(
                    id,
                    label,
                    None,
                    navigation == current,
                    colors,
                    cx.listener(move |this, _, _, cx| this.choose_navigation(navigation, cx)),
                )
            });
            let content = menu(strings.navigation_title, colors)
                .w(px(OPTIONS_WIDTH))
                .children(items);
            let page = cx.weak_entity();
            popover(window, content, move |_, cx| {
                // A falha só ocorre se a página já foi destruída.
                let _ = page.update(cx, |page, cx| page.close_menu(cx));
            })
        });
        let control = div()
            .relative()
            .flex_none()
            .w(px(SELECT_WIDTH))
            .child(trigger)
            .children(list);

        setting_row(
            strings.navigation_title,
            strings.navigation_body,
            None,
            &self.query(cx),
            &[strings.navigation_sidebar, strings.navigation_top],
            colors,
            control,
        )
    }

    fn toggle_close_menu(&mut self, cx: &mut Context<Self>) {
        self.choosing_close = !self.choosing_close;
        self.choosing_navigation = false;
        cx.notify();
    }

    fn choose_close_behavior(&mut self, behavior: CloseBehavior, cx: &mut Context<Self>) {
        Settings::set_close_behavior(behavior, cx);
        self.close_menu(cx);
    }

    fn toggle_minimize_to_tray(&mut self, cx: &mut Context<Self>) {
        self.tray_flips.flip();
        let minimize = !Settings::preferences(cx).minimize_to_tray;
        Settings::set_minimize_to_tray(minimize, cx);
        cx.notify();
    }

    fn render_close_behavior(
        &self,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let current = Settings::preferences(cx).close_behavior;
        let label = match current {
            CloseBehavior::Tray => strings.close_to_tray,
            CloseBehavior::Quit => strings.close_quit,
        };
        let trigger = select(
            "close-behavior",
            label.into(),
            self.choosing_close,
            colors,
            cx.listener(|this, _, _, cx| this.toggle_close_menu(cx)),
        );
        let list = self.choosing_close.then(|| {
            let options = [
                (
                    "close-to-tray",
                    CloseBehavior::Tray,
                    strings.close_to_tray,
                    None,
                ),
                (
                    "close-quit",
                    CloseBehavior::Quit,
                    strings.close_quit,
                    Some(strings.close_quit_warning),
                ),
            ];
            let items = options.map(|(id, behavior, label, warning)| {
                menu_choice(
                    id,
                    label,
                    warning,
                    behavior == current,
                    colors,
                    cx.listener(move |this, _, _, cx| this.choose_close_behavior(behavior, cx)),
                )
            });
            let content = menu(strings.close_behavior_title, colors)
                .w(px(OPTIONS_WIDTH))
                .children(items);
            let page = cx.weak_entity();
            popover(window, content, move |_, cx| {
                // A falha só ocorre se a página já foi destruída.
                let _ = page.update(cx, |page, cx| page.close_menu(cx));
            })
        });
        let control = div()
            .relative()
            .flex_none()
            .w(px(SELECT_WIDTH))
            .child(trigger)
            .children(list);

        setting_row(
            strings.close_behavior_title,
            strings.close_behavior_body,
            (current == CloseBehavior::Quit).then_some(strings.close_quit_warning),
            &self.query(cx),
            &[strings.close_to_tray, strings.close_quit],
            colors,
            control,
        )
    }
}

impl SettingsPage {
    fn render_general(
        &self,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let query = self.query(cx);
        let autostart = setting_row(
            strings.autostart_title,
            strings.autostart_body,
            self.state.failed.then_some(strings.autostart_error),
            &query,
            &[],
            colors,
            switch(
                "autostart-switch",
                self.state.enabled,
                true,
                self.autostart_flips.animation(),
                colors,
                cx.listener(|this, _, _, cx| this.toggle_autostart(cx)),
            ),
        );
        // Sem iniciar com o sistema, não há o que abrir minimizado.
        let start_minimized = setting_row(
            strings.start_minimized_title,
            strings.start_minimized_body,
            None,
            &query,
            &[],
            colors,
            switch(
                "start-minimized-switch",
                self.state.enabled && Settings::preferences(cx).start_minimized,
                self.state.enabled,
                self.minimized_flips.animation(),
                colors,
                cx.listener(|this, _, _, cx| this.toggle_start_minimized(cx)),
            ),
        );
        let minimize_to_tray = setting_row(
            strings.minimize_to_tray_title,
            strings.minimize_to_tray_body,
            None,
            &query,
            &[],
            colors,
            switch(
                "minimize-to-tray-switch",
                Settings::preferences(cx).minimize_to_tray,
                true,
                self.tray_flips.animation(),
                colors,
                cx.listener(|this, _, _, cx| this.toggle_minimize_to_tray(cx)),
            ),
        );
        let navigation = self.render_navigation(strings, colors, window, cx);
        let close_behavior = self.render_close_behavior(strings, colors, window, cx);
        let backup_row = self.render_backup(strings, colors, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .pr(px(10.))
            .child(autostart)
            .child(start_minimized)
            .child(minimize_to_tray)
            .child(navigation)
            .child(close_behavior)
            .child(backup_row)
    }
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Settings::palette(window.appearance(), cx);
        let strings = Settings::strings(cx);
        let found = found(&self.query(cx), strings);
        let current = shown(self.section, &found);

        let items = found.iter().map(|&section| {
            section_item(
                section.id(),
                section.icon(),
                section.title(strings),
                current == Some(section),
                colors,
                cx.listener(move |this, _, _, cx| this.choose_section(section, cx)),
            )
        });
        let list = div()
            .w(px(LIST_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.))
            .pr(px(14.))
            .border_r_1()
            .border_color(colors.border)
            .child(div().pb(px(6.)).child(self.search.clone()))
            .children(items)
            .when(found.is_empty(), |list| {
                list.child(
                    div()
                        .px(px(10.))
                        .text_color(colors.text_muted)
                        .child(strings.settings_no_results),
                )
            });

        let content = current.map(|section| {
            let body = match section {
                Section::General => self.render_general(strings, colors, window, cx),
                Section::Shortcuts => self.render_shortcuts(strings, colors, cx),
                Section::Hub => self.render_hub(strings, colors, cx),
                Section::Storage => self.render_storage(strings, colors, cx),
            };
            div()
                .size_full()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(section.title(strings)),
                )
                .child(scroll_area("settings-scroll", &self.scroll, colors, body))
        });

        scaffold(
            strings.nav_settings,
            strings.settings_subtitle,
            colors,
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap(px(18.))
                .child(list)
                .child(div().flex_1().min_w_0().h_full().children(content)),
        )
    }
}

/// A largura de uma coluna de tecla na tabela de atalhos.
const KEY_COLUMN: f32 = 210.;

/// Uma linha da tabela de atalhos, com as colunas separadas.
fn table_row() -> Div {
    div().flex().items_center().gap(px(24.)).px(px(18.))
}

/// Uma seção na lista, marcada quando é a mostrada.
fn section_item(
    id: &'static str,
    name: IconName,
    label: &'static str,
    active: bool,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let color = if active {
        colors.text
    } else {
        colors.text_muted
    };

    div()
        .id(id)
        .h(px(34.))
        .px(px(10.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .rounded(px(9.))
        .cursor_pointer()
        .text_color(color)
        .when(active, |item| item.bg(colors.selected))
        .when(!active, |item| item.hover(|style| style.bg(colors.hover)))
        .on_click(on_click)
        .child(icon(name, 16., color))
        .child(label)
}

/// Cartão de uma opção: textos à esquerda e o controle à direita. `warning`
/// destaca uma falha ou uma consequência da escolha atual. A opção que tem o que
/// foi buscado, no título, na descrição ou nas `choices` da lista, é realçada.
fn setting_row<C: IntoElement>(
    title: &'static str,
    body: &'static str,
    warning: Option<&'static str>,
    query: &str,
    choices: &[&str],
    colors: Palette,
    control: C,
) -> impl IntoElement + use<C> {
    let found = is_found(query, &[title, body], choices);

    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .px(px(18.))
        .py(px(14.))
        .rounded(px(12.))
        .border_1()
        .border_color(if found { colors.accent } else { colors.border })
        .bg(colors.raised)
        .child(
            // `min_w_0` permite que o texto quebre linha em janelas estreitas.
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(highlighted(title, query, colors)),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(colors.text_muted)
                        .child(highlighted(body, query, colors)),
                )
                .when_some(warning, |column, warning| {
                    column.child(
                        div()
                            .text_size(px(12.5))
                            .text_color(colors.warning)
                            .child(warning),
                    )
                }),
        )
        .child(control)
}

/// Se a opção deve ser realçada. Sem busca, nenhuma é.
fn is_found(query: &str, texts: &[&str], choices: &[&str]) -> bool {
    !query.trim().is_empty() && (matches(query, texts) || matches(query, choices))
}

/// O texto com o que foi buscado marcado.
fn highlighted(text: &'static str, query: &str, colors: Palette) -> StyledText {
    let mark = HighlightStyle {
        background_color: Some(colors.accent.opacity(0.35)),
        ..HighlightStyle::default()
    };
    StyledText::new(text)
        .with_highlights(ranges(query, text).into_iter().map(|range| (range, mark)))
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, io};

    use super::*;
    use crate::i18n::Language;

    #[test]
    fn the_search_looks_at_names_and_contents() {
        let strings = Language::PortugueseBrazil.strings();

        assert_eq!(found("", strings), Section::ALL);
        assert_eq!(found("atalho", strings), [Section::Shortcuts, Section::Hub]);
        assert_eq!(
            found("app", strings),
            [Section::General, Section::Shortcuts, Section::Hub]
        );
        assert_eq!(found("armazenamento", strings), [Section::Storage]);
        // Só no conteúdo, e sem o acento.
        assert_eq!(found("navegacao", strings), [Section::General]);
        assert!(found("disco", strings).is_empty());
    }

    #[test]
    fn only_options_with_the_search_are_highlighted() {
        assert!(is_found("minimizado", &["Iniciar minimizado"], &[]));
        assert!(is_found("lateral", &["Navegação"], &["Lateral"]));
        assert!(!is_found("minimizado", &["Minimizar para a bandeja"], &[]));
        assert!(!is_found("  ", &["Iniciar minimizado"], &["Lateral"]));
    }

    #[test]
    fn a_section_outside_the_results_gives_way_to_the_first_found() {
        assert_eq!(
            shown(Section::Shortcuts, &Section::ALL),
            Some(Section::Shortcuts)
        );
        assert_eq!(
            shown(Section::General, &[Section::Shortcuts]),
            Some(Section::Shortcuts)
        );
        assert_eq!(shown(Section::General, &[]), None);
    }

    #[derive(Default)]
    struct FakeAutostart {
        enabled: Cell<bool>,
        refuses_changes: bool,
        unreadable: bool,
    }

    impl Autostart for FakeAutostart {
        fn is_enabled(&self) -> io::Result<bool> {
            if self.unreadable {
                Err(io::Error::other("leitura negada"))
            } else {
                Ok(self.enabled.get())
            }
        }

        fn set_enabled(&self, enabled: bool) -> io::Result<()> {
            if self.refuses_changes {
                Err(io::Error::other("escrita negada"))
            } else {
                self.enabled.set(enabled);
                Ok(())
            }
        }
    }

    #[test]
    fn toggling_changes_the_system_and_the_switch() {
        let system = FakeAutostart::default();

        let on = AutostartState::read(&system).toggle(&system);
        assert!(on.enabled && !on.failed && system.enabled.get());

        let off = on.toggle(&system);
        assert!(!off.enabled && !off.failed && !system.enabled.get());
    }

    #[test]
    fn a_refused_change_keeps_the_real_state_and_reports_it() {
        let system = FakeAutostart {
            refuses_changes: true,
            ..FakeAutostart::default()
        };

        let state = AutostartState::read(&system).toggle(&system);
        assert!(!state.enabled && state.failed);
    }

    #[test]
    fn an_unreadable_system_shows_off_with_an_error() {
        let system = FakeAutostart {
            unreadable: true,
            ..FakeAutostart::default()
        };

        let state = AutostartState::read(&system);
        assert!(!state.enabled && state.failed);
    }
}
