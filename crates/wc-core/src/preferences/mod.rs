//! Preferências do usuário e sua persistência.

mod store;

use serde::{Deserialize, Serialize};

use crate::{controller::Controller, hub::Shortcuts, profile::ControllerProfiles, recent::Recent};

pub use store::{
    CONFIG_DIR_ENV, PreferencesWriter, StoreError, adopt_old_folder, default_path, load,
    load_or_default, save,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    /// Acompanha o tema do Windows.
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanguagePreference {
    /// Acompanha o idioma do Windows, com inglês como reserva.
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "pt-BR")]
    PortugueseBrazil,
}

/// A página aberta por último, a primeira ao abrir o app.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PagePreference {
    #[default]
    Controls,
    Screenshots,
    Backups,
    Utilities,
    Settings,
}

/// Onde fica o menu de páginas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NavigationStyle {
    /// Barra lateral, à esquerda.
    Sidebar,
    /// Barra horizontal, abaixo da barra de título.
    #[default]
    Top,
}

/// O que acontece ao fechar a janela.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CloseBehavior {
    /// A janela vai para a bandeja do sistema e o app continua aberto.
    #[default]
    Tray,
    /// O app é encerrado.
    Quit,
}

/// Onde a janela estava, em pixels lógicos, para reabri-la no mesmo lugar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPlacement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Maximizada; a posição e o tamanho valem para quando for restaurada.
    pub maximized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme: ThemePreference,
    pub language: LanguagePreference,
    /// Minimizar a janela a recolhe para a bandeja do sistema.
    pub minimize_to_tray: bool,
    pub close_behavior: CloseBehavior,
    /// Aberto pelo Windows ao entrar, o app começa minimizado. Só vale com a
    /// inicialização automática ligada.
    pub start_minimized: bool,
    /// A última página aberta.
    pub last_page: PagePreference,
    pub navigation: NavigationStyle,
    /// Os controles que o app silenciou, para mostrá-los enquanto o Windows não
    /// os lista.
    pub silenced_controllers: Vec<Controller>,
    /// Os perfis de cada controle já configurado.
    pub controller_profiles: Vec<ControllerProfiles>,
    /// Os controles com a vibração do app desligada.
    pub muted_vibration: Vec<String>,
    /// O usuário desconsiderou o aviso da Game Bar.
    pub hide_game_bar_notice: bool,
    /// O máximo de colunas da grade de janelas no HUB.
    pub hub_columns: u8,
    /// A velocidade da rolagem no Controle de TV, em % da original.
    pub scroll_speed: u8,
    /// Mostrar as sugestões recentes no teclado virtual.
    pub recent_suggestions: bool,
    /// Palavras e combinações usadas no teclado virtual, a mais nova primeiro.
    pub recents: Vec<Recent>,
    /// Onde os prints são salvos; sem ela, `Imagens\WinControlled`.
    pub screenshots_dir: Option<std::path::PathBuf>,
    /// Sem programa em foco, o volume "do app" muda o geral.
    pub app_volume_falls_back: bool,
    /// Os atalhos do HUB.
    pub shortcuts: Shortcuts,
    /// A pasta que um backup novo já traz como destino.
    pub backup_dir: Option<std::path::PathBuf>,
    /// A última posição da janela; `None` até ela ser aberta pela primeira vez.
    /// Tabela no TOML: deve ser o último campo.
    pub window: Option<WindowPlacement>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: ThemePreference::default(),
            language: LanguagePreference::default(),
            minimize_to_tray: true,
            close_behavior: CloseBehavior::default(),
            start_minimized: false,
            last_page: PagePreference::default(),
            navigation: NavigationStyle::default(),
            silenced_controllers: Vec::new(),
            controller_profiles: Vec::new(),
            muted_vibration: Vec::new(),
            hide_game_bar_notice: false,
            hub_columns: crate::windows::DEFAULT_COLUMNS,
            scroll_speed: crate::pointer::DEFAULT_SCROLL_SPEED,
            recent_suggestions: true,
            recents: Vec::new(),
            screenshots_dir: None,
            app_volume_falls_back: true,
            shortcuts: Shortcuts::default(),
            backup_dir: None,
            window: None,
        }
    }
}
