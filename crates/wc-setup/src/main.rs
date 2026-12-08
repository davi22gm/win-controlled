//! Instalador e desinstalador do WinControlled.
//!
//! O mesmo executável faz os dois: sem argumentos instala; com `--uninstall`
//! (como o registrado no Windows) remove.

// Sem janela de console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod install;
mod shortcut;
mod strings;
mod ui;

use std::process::ExitCode;

pub const UNINSTALL_FLAG: &str = "--uninstall";
/// Já é a cópia temporária do desinstalador.
pub const RELOCATED_FLAG: &str = "--relocated";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|arg| arg == flag);
    let current = match std::env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            eprintln!("WinControlled-setup: caminho do executável indisponível: {error}");
            return ExitCode::FAILURE;
        }
    };

    if !has(UNINSTALL_FLAG) {
        return ui::run(ui::Mode::Install);
    }

    let relocated = has(RELOCATED_FLAG);
    if !relocated {
        match install::relocate_uninstaller(&current) {
            // A cópia temporária segue daqui.
            Ok(true) => return ExitCode::SUCCESS,
            Ok(false) => {}
            Err(error) => {
                eprintln!("WinControlled-setup: não foi possível preparar a remoção: {error}");
                return ExitCode::FAILURE;
            }
        }
    }

    let code = ui::run(ui::Mode::Uninstall);
    if relocated {
        install::delete_self_later(&current);
    }
    code
}
