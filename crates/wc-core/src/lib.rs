//! Domínio do WinControlled.
//!
//! Este crate não conhece a interface gráfica nem as APIs do sistema, o que
//! permite testar a lógica sem janela.

pub mod autostart;
pub mod backup;
pub mod backups;
pub mod controller;
pub mod files;
pub mod hub;
pub mod input;
pub mod keyboard;
pub mod log;
pub mod mixer;
pub mod pointer;
pub mod preferences;
pub mod profile;
pub mod recent;
pub mod screenshot;
pub mod tray;
pub mod utilities;
pub mod windows;

pub use autostart::Autostart;
pub use controller::{Connection, Controller, Controllers};
pub use preferences::{
    CloseBehavior, LanguagePreference, NavigationStyle, PagePreference, Preferences,
    ThemePreference, WindowPlacement,
};
pub use tray::{AppRequest, Tray, TrayLabels, WindowId};
