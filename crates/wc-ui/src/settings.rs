//! Estado global de preferências da interface.

use gpui::{App, BorrowAppContext as _, Global, WindowAppearance};
use wc_core::{
    CloseBehavior, Controller, LanguagePreference, NavigationStyle, PagePreference, Preferences,
    ThemePreference, WindowPlacement,
    backup::merge_settings,
    hub::{Binding, HubAction},
    pointer::{MAX_SCROLL_SPEED, MIN_SCROLL_SPEED},
    preferences::PreferencesWriter,
    profile::ControllerProfiles,
    recent::{Recent, remember},
    windows::MAX_COLUMNS,
};

use crate::{
    i18n::{Language, Strings},
    theme::{Palette, ThemeMode},
};

pub struct Settings {
    preferences: Preferences,
    system_language: Language,
    writer: Option<PreferencesWriter>,
}

impl Global for Settings {}

impl Settings {
    pub fn init(preferences: Preferences, writer: Option<PreferencesWriter>, cx: &mut App) {
        cx.set_global(Self {
            preferences,
            system_language: Language::system(),
            writer,
        });

        // Garante que a última alteração chegue ao disco antes de o processo sair.
        cx.on_app_quit(|cx| {
            if let Some(writer) = &cx.global::<Self>().writer {
                writer.flush();
            }
            async {}
        })
        .detach();
    }

    pub fn preferences(cx: &App) -> &Preferences {
        &cx.global::<Self>().preferences
    }

    pub fn system_language(cx: &App) -> Language {
        cx.global::<Self>().system_language
    }

    pub fn language(cx: &App) -> Language {
        let settings = cx.global::<Self>();
        Language::resolve(settings.preferences.language, settings.system_language)
    }

    pub fn strings(cx: &App) -> &'static Strings {
        Self::language(cx).strings()
    }

    pub fn palette(system: WindowAppearance, cx: &App) -> Palette {
        ThemeMode::resolve(Self::preferences(cx).theme, system).palette()
    }

    pub fn set_theme(theme: ThemePreference, cx: &mut App) {
        Self::update(cx, |preferences| preferences.theme = theme);
    }

    pub fn set_language(language: LanguagePreference, cx: &mut App) {
        Self::update(cx, |preferences| preferences.language = language);
    }

    pub fn set_minimize_to_tray(minimize: bool, cx: &mut App) {
        Self::update(cx, |preferences| preferences.minimize_to_tray = minimize);
    }

    pub fn set_start_minimized(minimized: bool, cx: &mut App) {
        Self::update(cx, |preferences| preferences.start_minimized = minimized);
    }

    /// Lembra ou esquece um controle silenciado.
    pub fn remember_silenced(controller: &Controller, silenced: bool, cx: &mut App) {
        Self::update(cx, |preferences| {
            let known = &mut preferences.silenced_controllers;
            known.retain(|other| other.id != controller.id);
            if silenced {
                known.push(controller.clone());
            }
        });
    }

    /// Os perfis do controle `id`; só o padrão, se nunca foi configurado.
    pub fn profiles(id: &str, cx: &App) -> ControllerProfiles {
        Self::preferences(cx)
            .controller_profiles
            .iter()
            .find(|all| all.controller == id)
            .cloned()
            .map_or_else(
                || ControllerProfiles::new(id.to_string()),
                ControllerProfiles::fixed,
            )
    }

    pub fn set_profiles(profiles: ControllerProfiles, cx: &mut App) {
        Self::update(cx, |preferences| {
            let all = &mut preferences.controller_profiles;
            match all
                .iter_mut()
                .find(|other| other.controller == profiles.controller)
            {
                Some(known) => *known = profiles,
                None => all.push(profiles),
            }
        });
    }

    /// Troca as configurações pelas de um arquivo exportado.
    pub fn import(imported: Preferences, cx: &mut App) {
        Self::update(cx, |preferences| {
            *preferences = merge_settings(preferences, imported);
        });
    }

    pub fn set_shortcut(action: HubAction, secondary: bool, binding: Binding, cx: &mut App) {
        Self::update(cx, |preferences| {
            preferences.shortcuts.set(action, secondary, binding);
        });
    }

    pub fn set_vibration(id: &str, on: bool, cx: &mut App) {
        Self::update(cx, |preferences| {
            let muted = &mut preferences.muted_vibration;
            muted.retain(|other| other != id);
            if !on {
                muted.push(id.to_string());
            }
        });
    }

    pub fn hide_game_bar_notice(cx: &mut App) {
        Self::update(cx, |preferences| preferences.hide_game_bar_notice = true);
    }

    pub fn set_hub_columns(columns: u8, cx: &mut App) {
        Self::update(cx, |preferences| {
            preferences.hub_columns = columns.clamp(1, MAX_COLUMNS);
        });
    }

    pub fn set_scroll_speed(speed: u8, cx: &mut App) {
        Self::update(cx, |preferences| {
            preferences.scroll_speed = speed.clamp(MIN_SCROLL_SPEED, MAX_SCROLL_SPEED);
        });
    }

    pub fn remember(item: Recent, cx: &mut App) {
        if Self::preferences(cx).recent_suggestions {
            Self::update(cx, |preferences| remember(&mut preferences.recents, item));
        }
    }

    /// Desligar também apaga o que estava guardado.
    pub fn set_recent_suggestions(on: bool, cx: &mut App) {
        Self::update(cx, |preferences| {
            preferences.recent_suggestions = on;
            if !on {
                preferences.recents.clear();
            }
        });
    }

    pub fn clear_recents(cx: &mut App) {
        Self::update(cx, |preferences| preferences.recents.clear());
    }

    pub fn set_screenshots_dir(folder: Option<std::path::PathBuf>, cx: &mut App) {
        Self::update(cx, |preferences| preferences.screenshots_dir = folder);
    }

    pub fn set_backup_dir(folder: Option<std::path::PathBuf>, cx: &mut App) {
        Self::update(cx, |preferences| preferences.backup_dir = folder);
    }

    pub fn set_app_volume_falls_back(on: bool, cx: &mut App) {
        Self::update(cx, |preferences| preferences.app_volume_falls_back = on);
    }

    pub fn set_close_behavior(behavior: CloseBehavior, cx: &mut App) {
        Self::update(cx, |preferences| preferences.close_behavior = behavior);
    }

    pub fn set_window_placement(placement: WindowPlacement, cx: &mut App) {
        Self::update(cx, |preferences| preferences.window = Some(placement));
    }

    pub fn set_navigation(navigation: NavigationStyle, cx: &mut App) {
        Self::update(cx, |preferences| preferences.navigation = navigation);
    }

    pub fn set_last_page(page: PagePreference, cx: &mut App) {
        Self::update(cx, |preferences| preferences.last_page = page);
    }

    /// Aplica a mudança, agenda a gravação e redesenha as janelas.
    fn update(cx: &mut App, change: impl FnOnce(&mut Preferences)) {
        let changed = cx.update_global::<Self, _>(|settings, _| {
            let mut preferences = settings.preferences.clone();
            change(&mut preferences);
            if preferences == settings.preferences {
                return false;
            }
            settings.preferences = preferences.clone();
            if let Some(writer) = &settings.writer {
                writer.save(preferences);
            }
            true
        });
        if changed {
            cx.refresh_windows();
        }
    }
}
