//! Textos da interface.
//!
//! Cada idioma é uma constante do tipo [`Strings`]. Uma tradução incompleta é um
//! erro de compilação, e consultar um texto custa apenas o acesso a um campo.

mod en;
mod pt_br;

use wc_core::LanguagePreference;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// Idioma de reserva.
    English,
    PortugueseBrazil,
}

impl Language {
    /// Reconhece etiquetas como `pt-BR`, `pt_PT.UTF-8` ou `en-US`.
    fn from_locale_tag(tag: &str) -> Option<Self> {
        let primary = tag.split(['-', '_', '.']).next()?;
        if primary.eq_ignore_ascii_case("pt") {
            Some(Self::PortugueseBrazil)
        } else if primary.eq_ignore_ascii_case("en") {
            Some(Self::English)
        } else {
            None
        }
    }

    /// Primeiro idioma suportado na ordem de preferência; inglês se nenhum for.
    fn from_locales(tags: impl IntoIterator<Item = String>) -> Self {
        tags.into_iter()
            .find_map(|tag| Self::from_locale_tag(&tag))
            .unwrap_or(Self::English)
    }

    /// Idioma de exibição configurado no sistema operacional.
    pub fn system() -> Self {
        Self::from_locales(sys_locale::get_locales())
    }

    /// Combina a escolha do usuário com o idioma do sistema.
    pub fn resolve(preference: LanguagePreference, system: Self) -> Self {
        match preference {
            LanguagePreference::System => system,
            LanguagePreference::English => Self::English,
            LanguagePreference::PortugueseBrazil => Self::PortugueseBrazil,
        }
    }

    pub const fn strings(self) -> &'static Strings {
        match self {
            Self::English => &en::STRINGS,
            Self::PortugueseBrazil => &pt_br::STRINGS,
        }
    }

    /// Nome do idioma escrito nele mesmo (nunca é traduzido).
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::PortugueseBrazil => "Português (Brasil)",
        }
    }

    pub const fn short_code(self) -> &'static str {
        match self {
            Self::English => "EN",
            Self::PortugueseBrazil => "PT",
        }
    }
}

#[derive(Debug)]
pub struct Strings {
    pub nav_controls: &'static str,
    pub nav_shortcuts: &'static str,
    pub nav_settings: &'static str,
    pub controls_subtitle: &'static str,
    pub controls_search: &'static str,
    pub controls_refresh: &'static str,
    pub controls_reloaded: &'static str,
    pub controls_empty: &'static str,
    pub controls_no_results: &'static str,
    pub controls_error: &'static str,
    pub connection_bluetooth: &'static str,
    pub connection_dongle: &'static str,
    pub connection_cable: &'static str,
    pub connection_unknown: &'static str,
    pub controls_silenced: &'static str,
    pub controls_silence: &'static str,
    pub controls_unsilence: &'static str,
    pub controls_waiting: &'static str,
    pub controls_silence_body: &'static str,
    pub controls_silence_error: &'static str,
    pub test_title: &'static str,
    pub test_silenced: &'static str,
    pub test_error: &'static str,
    pub test_buttons: &'static str,
    pub test_axes: &'static str,
    pub test_dpads: &'static str,
    pub test_vendor: &'static str,
    pub test_model: &'static str,
    pub test_revision: &'static str,
    pub test_left_stick: &'static str,
    pub test_right_stick: &'static str,
    pub test_axis: &'static str,
    pub test_extras: &'static str,
    pub test_adjust: &'static str,
    pub config_dead_zone: &'static str,
    pub config_reach: &'static str,
    pub config_min: &'static str,
    pub config_max: &'static str,
    pub config_save: &'static str,
    pub config_apply: &'static str,
    pub config_applied: &'static str,
    pub config_cancel: &'static str,
    pub config_unsaved: &'static str,
    pub config_preview_only: &'static str,
    pub profile_title: &'static str,
    pub profile_default: &'static str,
    pub profile_base_name: &'static str,
    pub profile_new: &'static str,
    pub profile_manage: &'static str,
    pub profile_close: &'static str,
    pub profile_rename: &'static str,
    pub profile_copy: &'static str,
    pub profile_copy_suffix: &'static str,
    pub profile_reset: &'static str,
    pub profile_delete: &'static str,
    pub profile_reset_question: &'static str,
    pub profile_delete_question: &'static str,
    pub profile_name_hint: &'static str,
    pub profile_search: &'static str,
    pub profile_no_results: &'static str,
    pub profile_clear_search: &'static str,
    pub transfer_export: &'static str,
    pub transfer_import: &'static str,
    pub transfer_send: &'static str,
    pub transfer_send_one: &'static str,
    pub transfer_send_all: &'static str,
    pub transfer_no_targets: &'static str,
    pub transfer_added: &'static str,
    pub transfer_left_out: &'static str,
    pub transfer_imported: &'static str,
    pub transfer_exported: &'static str,
    pub transfer_export_error: &'static str,
    pub transfer_import_error: &'static str,
    pub backup_title: &'static str,
    pub backup_body: &'static str,
    pub backup_warning: &'static str,
    pub backup_confirm: &'static str,
    pub backup_done: &'static str,
    pub shortcuts_subtitle: &'static str,
    pub shortcut_hub: &'static str,
    pub shortcut_hub_body: &'static str,
    pub shortcut_keyboard: &'static str,
    pub shortcut_keyboard_body: &'static str,
    pub shortcut_cursor: &'static str,
    pub shortcut_cursor_body: &'static str,
    pub shortcut_action: &'static str,
    pub shortcut_primary: &'static str,
    pub shortcut_secondary: &'static str,
    pub shortcut_press: &'static str,
    pub shortcut_none: &'static str,
    pub shortcut_clear: &'static str,
    pub hub_show_keyboard: &'static str,
    pub hub_show_cursor: &'static str,
    pub hub_tv: &'static str,
    pub hub_clear_recents: &'static str,
    pub hub_tv_preferences: &'static str,
    pub hub_hint_default: &'static str,
    pub scroll_speed_title: &'static str,
    pub scroll_speed_body: &'static str,
    pub hub_close: &'static str,
    pub hub_space: &'static str,
    pub hub_close_keyboard: &'static str,
    pub hub_hint_press: &'static str,
    pub hub_hint_close: &'static str,
    pub hub_hint_erase: &'static str,
    pub hub_hint_shift: &'static str,
    pub hub_hint_caret: &'static str,
    pub hub_focused: &'static str,
    pub quick_fallback: &'static str,
    pub fallback_title: &'static str,
    pub fallback_body: &'static str,
    pub hub_shortcut_change: &'static str,
    pub hub_shortcut_waiting: &'static str,
    pub hub_shortcut_refused: &'static str,
    pub shortcut_grid: &'static str,
    pub shortcut_grid_body: &'static str,
    pub shortcut_mixer: &'static str,
    pub shortcut_mixer_body: &'static str,
    pub shortcut_volume_up: &'static str,
    pub shortcut_volume_up_body: &'static str,
    pub shortcut_volume_down: &'static str,
    pub shortcut_volume_down_body: &'static str,
    pub shortcut_app_volume_up: &'static str,
    pub shortcut_app_volume_up_body: &'static str,
    pub shortcut_app_volume_down: &'static str,
    pub shortcut_app_volume_down_body: &'static str,
    pub shortcut_close_app: &'static str,
    pub shortcut_close_app_body: &'static str,
    pub shortcut_switch_app: &'static str,
    pub shortcut_switch_app_body: &'static str,
    pub quick_no_app: &'static str,
    pub quick_no_audio: &'static str,
    pub quick_closing: &'static str,
    pub quick_killed: &'static str,
    pub quick_no_previous: &'static str,
    pub hub_master_volume: &'static str,
    pub hub_muted: &'static str,
    pub hub_no_audio: &'static str,
    pub hub_tip_adjust: &'static str,
    pub hub_tip_volume: &'static str,
    pub hub_tip_done: &'static str,
    pub nav_screenshots: &'static str,
    pub screenshots_subtitle: &'static str,
    pub shots_refresh: &'static str,
    pub shots_open_folder: &'static str,
    pub shots_empty: &'static str,
    pub shots_all: &'static str,
    pub shots_today: &'static str,
    pub shots_yesterday: &'static str,
    pub shots_week: &'static str,
    pub shots_month: &'static str,
    pub shots_more: &'static str,
    pub shots_loading: &'static str,
    pub shots_reveal: &'static str,
    pub shots_error: &'static str,
    pub shots_folder_title: &'static str,
    pub shots_folder_body: &'static str,
    pub shots_folder_default: &'static str,
    pub shots_folder_choose: &'static str,
    pub shots_folder_reset: &'static str,
    pub nav_utilities: &'static str,
    pub utilities_subtitle: &'static str,
    pub utilities_search: &'static str,
    pub utilities_no_results: &'static str,
    pub util_running: &'static str,
    pub util_audio_title: &'static str,
    pub util_audio_body: &'static str,
    pub util_audio_keywords: &'static str,
    pub util_audio_action: &'static str,
    pub util_audio_done: &'static str,
    pub util_audio_error: &'static str,
    pub util_network_title: &'static str,
    pub util_network_body: &'static str,
    pub util_network_keywords: &'static str,
    pub util_network_action: &'static str,
    pub util_network_warning: &'static str,
    pub util_network_confirm: &'static str,
    pub util_network_done: &'static str,
    pub util_network_error: &'static str,
    pub util_cache_title: &'static str,
    pub util_cache_body: &'static str,
    pub util_cache_keywords: &'static str,
    pub util_cache_action: &'static str,
    pub util_cache_total: &'static str,
    pub util_cache_calculating: &'static str,
    pub util_folder_clean: &'static str,
    pub util_details_show: &'static str,
    pub util_details_hide: &'static str,
    pub util_cache_freed: &'static str,
    pub util_cache_skipped: &'static str,
    pub util_cache_declined: &'static str,
    pub util_dir_user_temp: &'static str,
    pub util_dir_windows_temp: &'static str,
    pub util_dir_prefetch: &'static str,
    pub util_dir_updates: &'static str,
    pub util_dir_reports: &'static str,
    pub util_dir_dumps: &'static str,
    pub util_dir_shaders: &'static str,
    pub util_dir_web: &'static str,
    pub hub_screenshot: &'static str,
    pub hub_screenshot_saved: &'static str,
    pub hub_screenshot_failed: &'static str,
    pub hub_tip_open: &'static str,
    pub hub_tip_more: &'static str,
    pub hub_window_open: &'static str,
    pub hub_window_close: &'static str,
    pub hub_window_kill: &'static str,
    pub hub_window_confirm: &'static str,
    pub hub_menu_choose: &'static str,
    pub recents_title: &'static str,
    pub recents_body: &'static str,
    pub recents_clear: &'static str,
    pub settings_hub: &'static str,
    pub hub_columns_title: &'static str,
    pub hub_columns_body: &'static str,
    pub hub_no_windows: &'static str,
    pub hub_minimized: &'static str,
    pub game_bar_title: &'static str,
    pub game_bar_notice: &'static str,
    pub game_bar_disable: &'static str,
    pub game_bar_ignore: &'static str,
    pub game_bar_body: &'static str,
    pub game_bar_settings: &'static str,
    pub game_bar_error: &'static str,
    pub hub_hint_combine: &'static str,
    pub hub_preview_hint: &'static str,
    pub vibration_title: &'static str,
    pub vibration_body: &'static str,
    pub settings_subtitle: &'static str,
    pub settings_general: &'static str,
    pub settings_search: &'static str,
    pub settings_no_results: &'static str,
    pub autostart_title: &'static str,
    pub autostart_body: &'static str,
    pub autostart_error: &'static str,
    pub start_minimized_title: &'static str,
    pub start_minimized_body: &'static str,
    pub minimize_to_tray_title: &'static str,
    pub minimize_to_tray_body: &'static str,
    pub navigation_title: &'static str,
    pub navigation_body: &'static str,
    pub navigation_sidebar: &'static str,
    pub navigation_top: &'static str,
    pub close_behavior_title: &'static str,
    pub close_behavior_body: &'static str,
    pub close_to_tray: &'static str,
    pub close_quit: &'static str,
    pub close_quit_warning: &'static str,
    pub tray_open: &'static str,
    pub tray_quit: &'static str,
    pub theme: &'static str,
    pub theme_system: &'static str,
    pub theme_light: &'static str,
    pub theme_dark: &'static str,
    pub language: &'static str,
    pub language_system: &'static str,
    pub nav_backups: &'static str,
    pub bk_backups_subtitle: &'static str,
    pub bk_settings_storage: &'static str,
    pub bk_storage_dir_title: &'static str,
    pub bk_storage_dir_body: &'static str,
    pub bk_storage_dir_none: &'static str,
    pub bk_choose: &'static str,
    pub bk_clear: &'static str,
    pub bk_add_backup: &'static str,
    pub bk_backups_search: &'static str,
    pub bk_backups_empty_title: &'static str,
    pub bk_backups_empty_body: &'static str,
    pub bk_backups_create: &'static str,
    pub bk_backup_unnamed: &'static str,
    pub bk_backup_unsaved: &'static str,
    pub bk_backup_name: &'static str,
    pub bk_backup_name_placeholder: &'static str,
    pub bk_backup_sources: &'static str,
    pub bk_add_folder: &'static str,
    pub bk_add_files: &'static str,
    pub bk_backup_destinations: &'static str,
    pub bk_backup_destinations_body: &'static str,
    pub bk_nothing_added: &'static str,
    pub bk_open_location: &'static str,
    pub bk_open_missing: &'static str,
    pub bk_codename: &'static str,
    pub bk_codename_result: &'static str,
    pub bk_problem_codename: &'static str,
    pub bk_problem_codename_repeated: &'static str,
    pub bk_rename_title: &'static str,
    pub bk_rename_body: &'static str,
    pub bk_rename_checking: &'static str,
    pub bk_rename_count: &'static str,
    pub bk_rename_unreachable: &'static str,
    pub bk_rename_busy: &'static str,
    pub bk_rename_keep: &'static str,
    pub bk_rename_confirm: &'static str,
    pub bk_toast_renamed: &'static str,
    pub bk_toast_rename_failed: &'static str,
    pub bk_estimate_title: &'static str,
    pub bk_estimate_calculating: &'static str,
    pub bk_estimate_files: &'static str,
    pub bk_estimate_unreadable: &'static str,
    pub bk_estimate_total: &'static str,
    pub bk_estimate_failed: &'static str,
    pub bk_estimate_note: &'static str,
    pub bk_estimate_under_second: &'static str,
    pub bk_schedule_title: &'static str,
    pub bk_preset_15_minutes: &'static str,
    pub bk_preset_hourly: &'static str,
    pub bk_preset_6_hours: &'static str,
    pub bk_preset_daily: &'static str,
    pub bk_preset_weekly: &'static str,
    pub bk_preset_monthly: &'static str,
    pub bk_cron_title: &'static str,
    pub bk_cron_minute: &'static str,
    pub bk_cron_hour: &'static str,
    pub bk_cron_day: &'static str,
    pub bk_cron_month: &'static str,
    pub bk_cron_weekday: &'static str,
    pub bk_cron_help: &'static str,
    pub bk_cancel: &'static str,
    pub bk_save: &'static str,
    pub bk_delete: &'static str,
    pub bk_problem_name: &'static str,
    pub bk_problem_sources: &'static str,
    pub bk_problem_destinations: &'static str,
    pub bk_problem_inside: &'static str,
    pub bk_problem_schedule: &'static str,
    pub bk_save_failed: &'static str,
    pub bk_backup_active: &'static str,
    pub bk_backup_active_body: &'static str,
    pub bk_backup_inactive: &'static str,
    pub bk_backup_folder: &'static str,
    pub bk_delete_title: &'static str,
    pub bk_delete_body: &'static str,
    pub bk_delete_copies: &'static str,
    pub bk_delete_failed: &'static str,
    pub bk_problem_name_invalid: &'static str,
    pub bk_problem_name_taken: &'static str,
    pub bk_usage_title: &'static str,
    pub bk_usage_unknown: &'static str,
    pub bk_usage_refresh: &'static str,
    pub bk_run_title: &'static str,
    pub bk_run_now: &'static str,
    pub bk_run_queued: &'static str,
    pub bk_run_running: &'static str,
    pub bk_run_done: &'static str,
    pub bk_run_failed: &'static str,
    pub bk_run_save_first: &'static str,
    pub bk_delete_working: &'static str,
    pub bk_toast_saved: &'static str,
    pub bk_toast_done: &'static str,
    pub bk_toast_failed: &'static str,
    pub bk_toast_deleted: &'static str,
    pub bk_toast_recount_failed: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locales(tags: &[&str]) -> Language {
        Language::from_locales(tags.iter().map(|tag| tag.to_string()))
    }

    #[test]
    fn any_portuguese_locale_selects_portuguese() {
        for tag in ["pt-BR", "pt-PT", "pt", "pt_BR.UTF-8", "PT-br"] {
            assert_eq!(locales(&[tag]), Language::PortugueseBrazil, "{tag}");
        }
    }

    #[test]
    fn unsupported_or_missing_locales_fall_back_to_english() {
        assert_eq!(locales(&["de-DE", "ja-JP"]), Language::English);
        assert_eq!(locales(&[]), Language::English);
        assert_eq!(locales(&[""]), Language::English);
    }

    #[test]
    fn system_order_of_preference_is_respected() {
        assert_eq!(locales(&["en-US", "pt-BR"]), Language::English);
        assert_eq!(locales(&["de-DE", "pt-BR"]), Language::PortugueseBrazil);
    }

    #[test]
    fn user_choice_overrides_the_system() {
        let system = Language::PortugueseBrazil;
        assert_eq!(
            Language::resolve(LanguagePreference::English, system),
            Language::English
        );
        assert_eq!(
            Language::resolve(LanguagePreference::System, system),
            system
        );
    }
}
