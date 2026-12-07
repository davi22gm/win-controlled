//! Inicialização automática pela chave `Run` do usuário atual no registro. Não
//! exige privilégios de administrador.

use std::io;

use wc_core::Autostart;
use windows_registry::{CURRENT_USER, Key};

/// Programas abertos quando o usuário entra no Windows.
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Onde o Gerenciador de Tarefas anota os itens que o usuário desativou.
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// Nome da entrada nas duas chaves.
const ENTRY: &str = "Win-Controlled";
/// Argumento da entrada, para o app saber que o Windows o abriu ao entrar.
pub const AUTOSTART_FLAG: &str = "--autostart";
/// Maior comando que o Windows aceita em uma entrada da chave `Run`.
const MAX_COMMAND: usize = 260;
/// `HRESULT` de "arquivo não encontrado": a chave ou o valor não existe.
const NOT_FOUND: u32 = 0x8007_0002;

pub struct WindowsAutostart {
    run_key: String,
    approved_key: String,
    /// Caminho deste executável, entre aspas; `None` se não for obtido.
    command: Option<String>,
}

impl WindowsAutostart {
    pub fn new() -> Self {
        let command = std::env::current_exe()
            .inspect_err(|error| wc_core::log!("caminho do executável indisponível: {error}"))
            .ok()
            // As aspas protegem caminhos com espaços.
            .and_then(|path| path.to_str().map(|path| format!("\"{path}\"")));

        let autostart = Self {
            run_key: RUN_KEY.to_owned(),
            approved_key: APPROVED_KEY.to_owned(),
            command,
        };
        autostart.add_flag_to_old_entry();
        autostart
    }

    /// A linha gravada no registro: o executável e o argumento.
    fn entry(&self) -> io::Result<String> {
        Ok(format!("{} {AUTOSTART_FLAG}", self.command()?))
    }

    /// Uma entrada gravada antes do argumento existir continua ligada, mas sem
    /// ele o app não saberia que foi aberto pelo Windows. Ganha o argumento sem
    /// mudar se está ou não ativada.
    fn add_flag_to_old_entry(&self) {
        let (Ok(program), Ok(entry)) = (self.command(), self.entry()) else {
            return;
        };
        let registered = optional(
            CURRENT_USER
                .open(&self.run_key)
                .and_then(|key| key.get_string(ENTRY)),
        );
        if let Ok(Some(value)) = registered
            && value.eq_ignore_ascii_case(program)
            && let Err(error) = CURRENT_USER
                .create(&self.run_key)
                .and_then(|key| key.set_string(ENTRY, &entry))
        {
            wc_core::log!("não foi possível atualizar a inicialização automática: {error}");
        }
    }

    fn command(&self) -> io::Result<&str> {
        self.command
            .as_deref()
            .ok_or_else(|| io::Error::other("caminho do executável indisponível"))
    }

    /// O primeiro byte do valor é ímpar quando o item foi desativado.
    fn disabled_by_user(&self) -> io::Result<bool> {
        let value = optional(
            CURRENT_USER
                .open(&self.approved_key)
                .and_then(|key| key.get_value(ENTRY)),
        )?;
        Ok(value.is_some_and(|value| value.first().is_some_and(|byte| byte & 1 == 1)))
    }
}

impl Autostart for WindowsAutostart {
    /// Só conta a entrada que abre este executável: uma que aponte para outro
    /// caminho (app movido, por exemplo) aparece como desligada, e ligar de novo
    /// a corrige.
    fn is_enabled(&self) -> io::Result<bool> {
        let (program, entry) = (self.command()?, self.entry()?);
        let registered = optional(
            CURRENT_USER
                .open(&self.run_key)
                .and_then(|key| key.get_string(ENTRY)),
        )?;
        let ours = registered.is_some_and(|value| {
            value.eq_ignore_ascii_case(&entry) || value.eq_ignore_ascii_case(program)
        });
        Ok(ours && !self.disabled_by_user()?)
    }

    fn set_enabled(&self, enabled: bool) -> io::Result<()> {
        if enabled {
            let command = self.entry()?;
            if command.encode_utf16().count() > MAX_COMMAND {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "o caminho do executável é longo demais para iniciar com o Windows",
                ));
            }
            CURRENT_USER
                .create(&self.run_key)
                .and_then(|key| key.set_string(ENTRY, &command))
                .map_err(to_io)?;
        } else {
            remove_entry(&self.run_key)?;
        }
        // Sem anotação, o Windows considera o item ativado. Isso desfaz uma
        // desativação anterior e não deixa sobras ao desligar.
        remove_entry(&self.approved_key)
    }
}

/// Remove a entrada do app; não existir já é o resultado desejado.
fn remove_entry(path: &str) -> io::Result<()> {
    let removed = CURRENT_USER
        .options()
        .write()
        .open(path)
        .and_then(|key: Key| key.remove_value(ENTRY));
    optional(removed).map(drop)
}

/// Trata chave ou valor inexistente como ausência, e não como falha.
fn optional<T>(result: windows_registry::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.code().0 as u32 == NOT_FOUND => Ok(None),
        Err(error) => Err(to_io(error)),
    }
}

/// O crate não exporta o nome do tipo de erro; a mensagem basta.
fn to_io(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

#[cfg(test)]
mod tests {
    use windows_registry::Type;

    use super::*;

    const COMMAND: &str = r#""C:\Apps\Win-Controlled\win-controlled.exe""#;
    const ENTRY_LINE: &str = r#""C:\Apps\Win-Controlled\win-controlled.exe" --autostart"#;

    /// Chaves descartáveis, para não mexer na inicialização real do Windows.
    struct Sandbox {
        root: String,
        autostart: WindowsAutostart,
    }

    impl Sandbox {
        fn new(name: &str) -> Self {
            let root = format!(
                r"Software\Win-Controlled-Test-{}-{name}",
                std::process::id()
            );
            let autostart = WindowsAutostart {
                run_key: format!(r"{root}\Run"),
                approved_key: format!(r"{root}\Approved"),
                command: Some(COMMAND.to_owned()),
            };
            Self { root, autostart }
        }

        fn registered(&self) -> Option<String> {
            CURRENT_USER
                .open(&self.autostart.run_key)
                .and_then(|key| key.get_string(ENTRY))
                .ok()
        }

        /// Grava a anotação no formato do Gerenciador de Tarefas.
        fn approve(&self, first_byte: u8) {
            let mut value = [0; 12];
            value[0] = first_byte;
            CURRENT_USER
                .create(&self.autostart.approved_key)
                .unwrap()
                .set_bytes(ENTRY, Type::Bytes, &value)
                .unwrap();
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = CURRENT_USER.remove_tree(&self.root);
        }
    }

    #[test]
    fn turning_on_and_off_writes_and_removes_the_entry() {
        let sandbox = Sandbox::new("round-trip");
        let autostart = &sandbox.autostart;
        assert!(!autostart.is_enabled().unwrap());

        autostart.set_enabled(true).unwrap();
        assert!(autostart.is_enabled().unwrap());
        assert_eq!(sandbox.registered().as_deref(), Some(ENTRY_LINE));

        autostart.set_enabled(false).unwrap();
        assert!(!autostart.is_enabled().unwrap());
        assert_eq!(sandbox.registered(), None);
    }

    #[test]
    fn turning_off_what_was_never_on_succeeds() {
        let sandbox = Sandbox::new("never-on");
        sandbox.autostart.set_enabled(false).unwrap();
        assert!(!sandbox.autostart.is_enabled().unwrap());
    }

    #[test]
    fn respects_and_undoes_a_deactivation_made_in_the_task_manager() {
        let sandbox = Sandbox::new("task-manager");
        let autostart = &sandbox.autostart;
        autostart.set_enabled(true).unwrap();

        sandbox.approve(0x02);
        assert!(autostart.is_enabled().unwrap());

        sandbox.approve(0x03);
        assert!(!autostart.is_enabled().unwrap());

        autostart.set_enabled(true).unwrap();
        assert!(autostart.is_enabled().unwrap());
    }

    #[test]
    fn an_entry_for_another_executable_counts_as_off_until_replaced() {
        let sandbox = Sandbox::new("moved");
        let autostart = &sandbox.autostart;
        CURRENT_USER
            .create(&autostart.run_key)
            .unwrap()
            .set_string(ENTRY, r#""C:\Old\win-controlled.exe""#)
            .unwrap();
        assert!(!autostart.is_enabled().unwrap());

        autostart.set_enabled(true).unwrap();
        assert_eq!(sandbox.registered().as_deref(), Some(ENTRY_LINE));
    }

    #[test]
    fn an_entry_from_before_the_argument_is_still_on_and_gains_it() {
        let sandbox = Sandbox::new("old-entry");
        let autostart = &sandbox.autostart;
        CURRENT_USER
            .create(&autostart.run_key)
            .unwrap()
            .set_string(ENTRY, COMMAND)
            .unwrap();
        assert!(autostart.is_enabled().unwrap());

        autostart.add_flag_to_old_entry();

        assert_eq!(sandbox.registered().as_deref(), Some(ENTRY_LINE));
        assert!(autostart.is_enabled().unwrap());
    }

    #[test]
    fn an_entry_deactivated_in_the_task_manager_stays_so_after_gaining_the_argument() {
        let sandbox = Sandbox::new("old-entry-off");
        let autostart = &sandbox.autostart;
        CURRENT_USER
            .create(&autostart.run_key)
            .unwrap()
            .set_string(ENTRY, COMMAND)
            .unwrap();
        sandbox.approve(0x03);

        autostart.add_flag_to_old_entry();

        assert!(!autostart.is_enabled().unwrap());
    }

    #[test]
    fn rejects_a_command_longer_than_windows_accepts() {
        let mut sandbox = Sandbox::new("too-long");
        sandbox.autostart.command = Some("a".repeat(MAX_COMMAND + 1));

        assert!(sandbox.autostart.set_enabled(true).is_err());
        assert_eq!(sandbox.registered(), None);
    }
}
