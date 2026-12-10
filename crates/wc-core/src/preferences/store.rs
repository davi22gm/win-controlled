//! Leitura e escrita das preferências em TOML.
//!
//! A escrita acontece em uma thread própria para que a interface nunca espere
//! pelo disco, e é atômica (arquivo temporário + renomeação) para que uma queda
//! no meio da gravação não corrompa o arquivo.

use std::{
    env, fmt, fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
};

use toml::Value;

use super::Preferences;
use crate::files;

/// Variável de ambiente que substitui o diretório de configuração (testes e
/// instalações portáteis).
pub const CONFIG_DIR_ENV: &str = "WIN_CONTROLLED_CONFIG_DIR";

const APP_DIR: &str = "WinControlled";
/// O nome usado antes; a pasta dele é renomeada na primeira abertura.
const OLD_APP_DIR: &str = "Win-Controlled";

/// Traz a pasta do nome antigo, se a nova ainda não existe. Em `appdata`.
fn adopt(appdata: &Path) -> io::Result<()> {
    let (old, new) = (appdata.join(OLD_APP_DIR), appdata.join(APP_DIR));
    if old.is_dir() && !new.exists() {
        fs::rename(old, new)?;
    }
    Ok(())
}

/// Chamada uma vez, antes de ler as preferências.
pub fn adopt_old_folder() {
    if let Some(appdata) = env::var_os("APPDATA")
        && let Err(error) = adopt(Path::new(&appdata))
    {
        crate::log!("as preferências antigas não foram trazidas: {error}");
    }
}
const FILE_NAME: &str = "settings.toml";
/// A versão do formato do arquivo. Suba quando uma mudança fizer uma versão
/// anterior do app perder dados ao regravá-lo.
const VERSION: u32 = 1;

#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    Parse(toml::de::Error),
    Serialize(toml::ser::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "falha de E/S nas preferências: {error}"),
            Self::Parse(error) => write!(f, "arquivo de preferências inválido: {error}"),
            Self::Serialize(error) => write!(f, "falha ao serializar preferências: {error}"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Parse(error) => Some(error),
            Self::Serialize(error) => Some(error),
        }
    }
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// `%APPDATA%\WinControlled\settings.toml`, ou o diretório definido em
/// [`CONFIG_DIR_ENV`]. `None` se o sistema não informar nenhum dos dois.
pub fn default_path() -> Option<PathBuf> {
    let dir = match env::var_os(CONFIG_DIR_ENV).filter(|value| !value.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env::var_os("APPDATA")?).join(APP_DIR),
    };
    Some(dir.join(FILE_NAME))
}

/// Carrega as preferências. Um arquivo inexistente equivale aos valores padrão.
pub fn load(path: &Path) -> Result<Preferences, StoreError> {
    match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).map_err(StoreError::Parse),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Preferences::default()),
        Err(error) => Err(error.into()),
    }
}

/// Carrega as preferências sem nunca impedir o app de abrir.
///
/// Um valor que não é entendido volta ao padrão sem levar os demais, e o
/// original é preservado como `settings.toml.invalid`. Um arquivo que nem TOML é
/// dá lugar aos padrões. O de uma versão mais nova ganha uma cópia antes de ser
/// regravado.
pub fn load_or_default(path: &Path) -> Preferences {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                crate::log!("{}", StoreError::Io(error));
                preserve(path, "invalid");
            }
            return Preferences::default();
        }
    };
    let table: toml::Table = match toml::from_str(&text) {
        Ok(table) => table,
        Err(error) => {
            crate::log!("{}", StoreError::Parse(error));
            preserve(path, "invalid");
            return Preferences::default();
        }
    };
    let newer = table
        .get("version")
        .and_then(Value::as_integer)
        .is_some_and(|version| version > i64::from(VERSION));
    if newer {
        preserve(path, "newer");
    }
    toml::from_str(&text).unwrap_or_else(|error| {
        crate::log!("{}", StoreError::Parse(error));
        if !newer {
            preserve(path, "invalid");
        }
        salvage(Value::Table(table), &|value| read(value).is_some())
            .and_then(read)
            .unwrap_or_default()
    })
}

/// Copia o arquivo para um nome livre; o original é regravado depois.
fn preserve(path: &Path, label: &str) {
    if let Err(error) = fs::copy(path, files::spare_path(path, label)) {
        crate::log!("não foi possível preservar as preferências: {error}");
    }
}

fn read(value: Value) -> Option<Preferences> {
    value.try_into().ok()
}

/// O que dá para aproveitar de `value`: ele inteiro, se `fits` o aceitar; senão,
/// os campos de uma tabela ou os itens de uma lista que couberem, um a um.
fn salvage(value: Value, fits: &dyn Fn(Value) -> bool) -> Option<Value> {
    if fits(value.clone()) {
        return Some(value);
    }
    match value {
        Value::Table(table) => {
            let mut kept = toml::Table::new();
            for (key, value) in table {
                let with = |value| {
                    let mut candidate = kept.clone();
                    candidate.insert(key.clone(), value);
                    Value::Table(candidate)
                };
                if let Some(value) = salvage(value, &|value| fits(with(value))) {
                    kept.insert(key, value);
                }
            }
            Some(Value::Table(kept)).filter(|kept| fits(kept.clone()))
        }
        Value::Array(items) => {
            let mut kept = Vec::new();
            for item in items {
                let with = |item| {
                    let mut candidate = kept.clone();
                    candidate.push(item);
                    Value::Array(candidate)
                };
                if let Some(item) = salvage(item, &|item| fits(with(item))) {
                    kept.push(item);
                }
            }
            Some(Value::Array(kept)).filter(|kept| fits(kept.clone()))
        }
        _ => None,
    }
}

/// Grava as preferências de forma atômica.
pub fn save(path: &Path, preferences: &Preferences) -> Result<(), StoreError> {
    let text = toml::to_string_pretty(preferences).map_err(StoreError::Serialize)?;
    // Chaves soltas vêm antes das tabelas, então a versão abre o arquivo.
    files::write_atomic(path, &format!("version = {VERSION}\n{text}"))?;
    Ok(())
}

enum Message {
    Save(Box<Preferences>),
    Flush(Sender<()>),
}

/// Grava preferências em segundo plano. Pedidos acumulados são reduzidos ao
/// mais recente. Ao ser descartado, conclui o que estiver pendente.
pub struct PreferencesWriter {
    sender: Option<Sender<Message>>,
    thread: Option<JoinHandle<()>>,
}

impl PreferencesWriter {
    pub fn spawn(path: PathBuf) -> io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("preferences-writer".into())
            .spawn(move || write_loop(&path, &receiver))?;
        Ok(Self {
            sender: Some(sender),
            thread: Some(thread),
        })
    }

    /// Agenda a gravação e retorna imediatamente.
    pub fn save(&self, preferences: Preferences) {
        self.send(Message::Save(Box::new(preferences)));
    }

    /// Bloqueia até que todos os pedidos anteriores estejam no disco.
    pub fn flush(&self) {
        let (done, wait) = mpsc::channel();
        self.send(Message::Flush(done));
        // Erro aqui significa que a thread terminou; não há o que esperar.
        let _ = wait.recv();
    }

    fn send(&self, message: Message) {
        let delivered = self
            .sender
            .as_ref()
            .is_some_and(|sender| sender.send(message).is_ok());
        if !delivered {
            crate::log!("a thread de preferências não está disponível");
        }
    }
}

impl Drop for PreferencesWriter {
    fn drop(&mut self) {
        // Fechar o canal encerra o laço depois de processar a fila.
        self.sender.take();
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            crate::log!("a thread de preferências terminou com erro");
        }
    }
}

fn write_loop(path: &Path, receiver: &Receiver<Message>) {
    while let Ok(first) = receiver.recv() {
        let mut latest = None;
        let mut waiting = Vec::new();

        for message in std::iter::once(first).chain(receiver.try_iter()) {
            match message {
                Message::Save(preferences) => latest = Some(*preferences),
                Message::Flush(done) => waiting.push(done),
            }
        }

        if let Some(preferences) = latest
            && let Err(error) = save(path, &preferences)
        {
            crate::log!("{error}");
        }
        for done in waiting {
            // Quem pediu o flush pode ter desistido de esperar.
            let _ = done.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::preferences::{
        CloseBehavior, LanguagePreference, NavigationStyle, PagePreference, ThemePreference,
        WindowPlacement,
    };

    /// Diretório temporário exclusivo, removido ao final do teste.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = env::temp_dir().join(format!(
                "WinControlled-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn file(&self) -> PathBuf {
            self.0.join(FILE_NAME)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn custom() -> Preferences {
        Preferences {
            theme: ThemePreference::Light,
            language: LanguagePreference::PortugueseBrazil,
            minimize_to_tray: false,
            close_behavior: CloseBehavior::Quit,
            start_minimized: true,
            last_page: PagePreference::Settings,
            muted_vibration: vec!["pad".into()],
            hide_game_bar_notice: true,
            hub_columns: 2,
            scroll_speed: 175,
            recent_suggestions: false,
            recents: vec![crate::recent::Recent {
                text: "ola".into(),
                ..Default::default()
            }],
            screenshots_dir: Some(PathBuf::from(r"D:\Prints")),
            backup_dir: Some(PathBuf::from(r"D:\Backups")),
            app_volume_falls_back: false,
            shortcuts: {
                let mut shortcuts = crate::hub::Shortcuts::default();
                shortcuts.hub.primary = Default::default();
                shortcuts.hub.secondary.keys = vec![0x11, 0x4b];
                shortcuts
            },
            controller_profiles: vec![{
                let mut all = crate::profile::ControllerProfiles::new("pad".into());
                all.create("Perfil");
                all
            }],
            silenced_controllers: vec![crate::Controller {
                id: r"USB\VID_1&PID_2\A".into(),
                name: "Pad".into(),
                connection: crate::Connection::Dongle,
                vendor: 0x2dc8,
                product: 0x3106,
                revision: 0x0114,
                silenced: false,
            }],
            navigation: NavigationStyle::Sidebar,
            window: Some(WindowPlacement {
                x: -20,
                y: 30,
                width: 900,
                height: 600,
                maximized: true,
            }),
        }
    }

    #[test]
    fn the_old_folder_is_adopted_only_when_there_is_no_new_one() {
        let temp = TempDir::new();
        let appdata = temp.file().parent().unwrap().to_path_buf();
        fs::create_dir_all(appdata.join(OLD_APP_DIR)).unwrap();
        fs::write(appdata.join(OLD_APP_DIR).join(FILE_NAME), "antigo").unwrap();
        adopt(&appdata).unwrap();
        let moved = appdata.join(APP_DIR).join(FILE_NAME);
        assert_eq!(fs::read_to_string(&moved).unwrap(), "antigo");

        fs::create_dir_all(appdata.join(OLD_APP_DIR)).unwrap();
        adopt(&appdata).unwrap();
        assert!(appdata.join(OLD_APP_DIR).is_dir());
    }

    #[test]
    fn missing_file_yields_defaults() {
        let dir = TempDir::new();
        assert_eq!(load(&dir.file()).unwrap(), Preferences::default());
    }

    #[test]
    fn saved_preferences_are_loaded_back() {
        let dir = TempDir::new();
        let path = dir.0.join("nested").join(FILE_NAME);
        save(&path, &custom()).unwrap();
        save(&path, &custom()).unwrap(); // sobrescrever também funciona
        assert_eq!(load(&path).unwrap(), custom());
    }

    #[test]
    fn missing_fields_use_defaults() {
        let dir = TempDir::new();
        fs::write(dir.file(), "theme = \"dark\"\n").unwrap();
        let loaded = load(&dir.file()).unwrap();
        assert_eq!(loaded.theme, ThemePreference::Dark);
        assert_eq!(loaded.language, LanguagePreference::System);
        // A janela vai para a bandeja até o usuário escolher o contrário.
        assert!(loaded.minimize_to_tray);
        assert_eq!(loaded.close_behavior, CloseBehavior::Tray);
    }

    #[test]
    fn invalid_file_is_preserved_and_replaced_by_defaults() {
        let dir = TempDir::new();
        fs::write(dir.file(), "theme = ???").unwrap();
        assert_eq!(load_or_default(&dir.file()), Preferences::default());
        let preserved = dir.file().with_extension("toml.invalid");
        assert_eq!(fs::read_to_string(preserved).unwrap(), "theme = ???");
    }

    #[test]
    fn an_unknown_value_does_not_take_the_others_with_it() {
        let dir = TempDir::new();
        save(&dir.file(), &custom()).unwrap();
        let text = fs::read_to_string(dir.file())
            .unwrap()
            .replace("theme = \"light\"", "theme = \"sepia\"");
        assert!(text.contains("sepia"));
        fs::write(dir.file(), &text).unwrap();

        let mut expected = custom();
        expected.theme = ThemePreference::default();
        assert_eq!(load_or_default(&dir.file()), expected);
        let preserved = dir.file().with_extension("toml.invalid");
        assert_eq!(fs::read_to_string(preserved).unwrap(), text);
    }

    #[test]
    fn a_file_from_a_newer_version_is_copied_first() {
        let dir = TempDir::new();
        fs::write(dir.file(), "version = 99\ntheme = \"dark\"\n").unwrap();
        assert_eq!(load_or_default(&dir.file()).theme, ThemePreference::Dark);
        assert!(dir.file().with_extension("toml.newer").exists());
    }

    #[test]
    fn writer_persists_the_latest_value_on_flush() {
        let dir = TempDir::new();
        let writer = PreferencesWriter::spawn(dir.file()).unwrap();
        writer.save(Preferences::default());
        writer.save(custom());
        writer.flush();
        assert_eq!(load(&dir.file()).unwrap(), custom());
    }

    #[test]
    fn writer_persists_pending_value_on_drop() {
        let dir = TempDir::new();
        let writer = PreferencesWriter::spawn(dir.file()).unwrap();
        writer.save(custom());
        drop(writer);
        assert_eq!(load(&dir.file()).unwrap(), custom());
    }
}
