//! O que o instalador e o desinstalador fazem no disco e no registro. Nada aqui
//! conhece a interface: o andamento sai por `report`.
//!
//! Tudo vale para o usuário atual (`%LOCALAPPDATA%` e `HKCU`), então nenhuma
//! etapa pede permissão de administrador.

use std::{
    env, fs,
    io::{self, Write as _},
    os::windows::process::CommandExt as _,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

use windows::Win32::UI::WindowsAndMessaging::{
    SPI_SETCURSORS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows_registry::CURRENT_USER;

use crate::shortcut;

/// O app, gravado no executável do instalador.
const PAYLOAD: &[u8] = include_bytes!(env!("WC_PAYLOAD_PATH"));

pub const APP_NAME: &str = "WinControlled";
pub const APP_EXE: &str = "WinControlled.exe";
pub const UNINSTALLER: &str = "uninstall.exe";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const PUBLISHER: &str = "WinControlled";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\WinControlled";
/// As mesmas chaves e o mesmo argumento que o app usa (`wc-app/src/autostart.rs`).
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const AUTOSTART_FLAG: &str = "--autostart";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CHUNK: usize = 256 * 1024;

/// A instalação com o nome antigo, que esta substitui.
const OLD_NAME: &str = "Win-Controlled";
const OLD_EXE: &str = "win-controlled.exe";
const OLD_UNINSTALL_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Win-Controlled";
/// Permite abrir pelo "Executar" (Win+R) com qualquer das grafias.
const APP_PATHS: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths";
const ALIASES: [&str; 3] = [
    "WinControlled.exe",
    "Win-Controlled.exe",
    "Win Controlled.exe",
];
/// Vai na descrição do atalho, que a busca do Windows pode consultar.
const DESCRIPTION: &str = "WinControlled (Win Controlled, Win-Controlled): controle, joystick";

/// Uma etapa, na ordem em que acontece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    CloseApp,
    Files,
    Shortcuts,
    Registry,
}

impl Step {
    pub const ALL: [Self; 4] = [Self::CloseApp, Self::Files, Self::Shortcuts, Self::Registry];
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress {
    Started(Step),
    /// Quanto dos arquivos já foi gravado, de 0 a 1.
    Files(f32),
}

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub dir: PathBuf,
    pub desktop_shortcut: bool,
    pub autostart: bool,
}

/// Onde instalar por padrão.
pub fn default_dir() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join("Programs")
        .join(APP_NAME)
}

/// A versão instalada, se houver.
pub fn installed_version() -> Option<String> {
    CURRENT_USER
        .open(UNINSTALL_KEY)
        .and_then(|key| key.get_string("DisplayVersion"))
        .ok()
}

/// Compara duas versões `1.2.3`, número a número. `None` se alguma não for válida.
pub fn compare_versions(a: &str, b: &str) -> Option<std::cmp::Ordering> {
    let parse = |version: &str| {
        version
            .trim_start_matches('v')
            .split('.')
            .map(|part| part.parse::<u32>().ok())
            .collect::<Option<Vec<_>>>()
    };
    let (mut a, mut b) = (parse(a)?, parse(b)?);
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    Some(a.cmp(&b))
}

/// O atalho da área de trabalho já existe.
pub fn desktop_shortcut_exists() -> bool {
    desktop_link().is_ok_and(|link| link.is_file())
}

/// A pasta de uma instalação anterior, se houver.
pub fn installed_dir() -> Option<PathBuf> {
    CURRENT_USER
        .open(UNINSTALL_KEY)
        .and_then(|key| key.get_string("InstallLocation"))
        .ok()
        .map(PathBuf::from)
        .filter(|dir| dir.join(APP_EXE).is_file() || dir.join(UNINSTALLER).is_file())
}

pub fn install(options: &InstallOptions, report: &dyn Fn(Progress)) -> io::Result<()> {
    if !options.dir.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the install folder must be an absolute path",
        ));
    }

    if PAYLOAD.is_empty() {
        return Err(io::Error::other(
            "this installer was built without the app; rebuild it with scripts/build-setup.ps1",
        ));
    }

    report(Progress::Started(Step::CloseApp));
    close_app();
    // O que o usuário tinha escolhido na instalação antiga continua valendo.
    let old = remove_old_install()?;
    let mut options = options.clone();
    options.autostart |= old.autostart;
    options.desktop_shortcut |= old.desktop_shortcut;

    report(Progress::Started(Step::Files));
    fs::create_dir_all(&options.dir)?;
    let exe = options.dir.join(APP_EXE);
    write_payload(&exe, report)?;
    install_uninstaller(&options.dir)?;

    report(Progress::Started(Step::Shortcuts));
    shortcut::create(&start_menu_link()?, &exe, DESCRIPTION)?;
    if options.desktop_shortcut {
        shortcut::create(&desktop_link()?, &exe, DESCRIPTION)?;
    } else {
        remove_file_if_exists(&desktop_link()?)?;
    }

    report(Progress::Started(Step::Registry));
    register(&options.dir, &exe)?;
    for alias in ALIASES {
        CURRENT_USER
            .create(format!(r"{APP_PATHS}\{alias}"))
            .and_then(|key| key.set_string("", exe.display().to_string()))
            .map_err(to_io)?;
    }
    if options.autostart {
        let command = format!("\"{}\" {AUTOSTART_FLAG}", exe.display());
        CURRENT_USER
            .create(RUN_KEY)
            .and_then(|key| key.set_string(APP_NAME, &command))
            .map_err(to_io)?;
        // Desfaz uma desativação anterior pelo Gerenciador de Tarefas.
        remove_value(APPROVED_KEY, APP_NAME);
    }
    Ok(())
}

pub fn uninstall(dir: &Path, remove_settings: bool, report: &dyn Fn(Progress)) -> io::Result<()> {
    report(Progress::Started(Step::CloseApp));
    close_app();

    report(Progress::Started(Step::Files));
    remove_file_if_exists(&dir.join(APP_EXE))?;
    // O desinstalador em execução está em outra pasta (ver `relocate`).
    remove_file_if_exists(&dir.join(UNINSTALLER))?;
    // Só remove a pasta se estiver vazia: nunca apaga o que não é do app.
    let _ = fs::remove_dir(dir);
    if remove_settings && let Some(appdata) = env::var_os("APPDATA") {
        let settings = PathBuf::from(appdata).join(APP_NAME);
        if settings.is_dir() {
            fs::remove_dir_all(settings)?;
        }
    }

    report(Progress::Started(Step::Shortcuts));
    remove_file_if_exists(&start_menu_link()?)?;
    remove_file_if_exists(&desktop_link()?)?;

    report(Progress::Started(Step::Registry));
    remove_value(RUN_KEY, APP_NAME);
    remove_value(APPROVED_KEY, APP_NAME);
    for alias in ALIASES {
        let _ = CURRENT_USER.remove_tree(format!(r"{APP_PATHS}\{alias}"));
    }
    // Falta de chave não é erro: já estava limpo.
    let _ = CURRENT_USER.remove_tree(UNINSTALL_KEY);
    Ok(())
}

#[derive(Debug, Default)]
struct OldInstall {
    autostart: bool,
    desktop_shortcut: bool,
}

/// Remove o que a instalação com o nome antigo deixou, e diz o que ela usava.
fn remove_old_install() -> io::Result<OldInstall> {
    let desktop = shortcut::desktop_dir()?.join(format!("{OLD_NAME}.lnk"));
    let old = OldInstall {
        autostart: CURRENT_USER
            .open(RUN_KEY)
            .and_then(|key| key.get_string(OLD_NAME))
            .is_ok(),
        desktop_shortcut: desktop.is_file(),
    };
    remove_file_if_exists(&desktop)?;
    remove_file_if_exists(&shortcut::start_menu_dir()?.join(format!("{OLD_NAME}.lnk")))?;
    remove_value(RUN_KEY, OLD_NAME);
    remove_value(APPROVED_KEY, OLD_NAME);
    let folder = CURRENT_USER
        .open(OLD_UNINSTALL_KEY)
        .and_then(|key| key.get_string("InstallLocation"))
        .ok()
        .map(PathBuf::from);
    if let Some(folder) = folder {
        remove_file_if_exists(&folder.join(OLD_EXE))?;
        remove_file_if_exists(&folder.join(UNINSTALLER))?;
        // Só some se ficar vazia.
        let _ = fs::remove_dir(&folder);
        let _ = CURRENT_USER.remove_tree(OLD_UNINSTALL_KEY);
    }
    Ok(old)
}

/// Se este executável é o desinstalador instalado, copia-o para a pasta
/// temporária e o executa de lá, porque um programa não apaga a si mesmo
/// enquanto roda. Retorna `true` quando a cópia assumiu e este processo deve
/// terminar.
pub fn relocate_uninstaller(current: &Path) -> io::Result<bool> {
    let Some(dir) = installed_dir() else {
        return Ok(false);
    };
    let inside = current.parent().is_some_and(|parent| parent == dir);
    if !inside {
        return Ok(false);
    }
    let copy = env::temp_dir().join(format!(
        "WinControlled-uninstall-{}.exe",
        std::process::id()
    ));
    fs::copy(current, &copy)?;
    Command::new(&copy)
        .arg(crate::UNINSTALL_FLAG)
        .arg(crate::RELOCATED_FLAG)
        .spawn()?;
    Ok(true)
}

/// Apaga o próprio executável depois que o processo terminar.
pub fn delete_self_later(path: &Path) {
    let command = format!(
        "ping 127.0.0.1 -n 3 >nul & del /f /q \"{}\"",
        path.display()
    );
    let _ = Command::new("cmd")
        .args(["/C", &command])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

pub fn launch(dir: &Path) {
    let exe = dir.join(APP_EXE);
    if let Err(error) = Command::new(&exe).current_dir(dir).spawn() {
        eprintln!("WinControlled-setup: não foi possível abrir o app: {error}");
    }
}

/// Encerra o app, se estiver rodando, para os arquivos poderem ser trocados.
fn close_app() {
    // Os dois nomes: o antigo pode estar aberto.
    let closed = [APP_EXE, OLD_EXE]
        .into_iter()
        .filter(|exe| {
            Command::new("taskkill")
                .args(["/F", "/T", "/IM", exe])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .is_ok_and(|output| output.status.success())
        })
        // Conta, em vez de parar no primeiro: os dois são tentados.
        .count()
        > 0;
    if closed {
        // Encerrado à força, o app não desfaz o cursor do controle.
        restore_cursors();
        // O Windows demora um instante para liberar o arquivo.
        thread::sleep(Duration::from_millis(700));
    }
}

/// Recarrega os cursores escolhidos pelo usuário no Windows.
#[allow(unsafe_code)]
fn restore_cursors() {
    // SAFETY: sem ponteiros; só recarrega o esquema de cursores.
    let restored = unsafe {
        SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if let Err(error) = restored {
        eprintln!("WinControlled-setup: cursor não restaurado: {error}");
    }
}

/// Grava o app em um arquivo temporário e o põe no lugar, informando o avanço.
fn write_payload(exe: &Path, report: &dyn Fn(Progress)) -> io::Result<()> {
    let partial = exe.with_extension("exe.new");
    {
        let mut file = fs::File::create(&partial)?;
        let mut written = 0;
        for chunk in PAYLOAD.chunks(CHUNK) {
            file.write_all(chunk)?;
            written += chunk.len();
            report(Progress::Files(written as f32 / PAYLOAD.len() as f32));
        }
        file.sync_all()?;
    }
    replace(&partial, exe)
}

/// O desinstalador é este mesmo executável.
fn install_uninstaller(dir: &Path) -> io::Result<()> {
    let target = dir.join(UNINSTALLER);
    let partial = dir.join("uninstall.exe.new");
    fs::copy(env::current_exe()?, &partial)?;
    replace(&partial, &target)
}

/// Troca o destino pelo arquivo novo; tenta de novo por alguns segundos, porque
/// um antivírus ou o próprio app ainda pode estar segurando o arquivo antigo.
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    let mut last = None;
    for _ in 0..40 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error) => last = Some(error),
        }
        thread::sleep(Duration::from_millis(100));
    }
    let _ = fs::remove_file(from);
    Err(last.unwrap_or_else(|| io::Error::other("rename failed")))
}

/// A entrada em "Aplicativos instalados" do Windows.
fn register(dir: &Path, exe: &Path) -> io::Result<()> {
    let key = CURRENT_USER.create(UNINSTALL_KEY).map_err(to_io)?;
    let uninstaller = dir.join(UNINSTALLER);
    let command = format!("\"{}\" {}", uninstaller.display(), crate::UNINSTALL_FLAG);
    let strings = [
        ("DisplayName", APP_NAME.to_owned()),
        ("DisplayVersion", VERSION.to_owned()),
        ("Publisher", PUBLISHER.to_owned()),
        ("InstallLocation", dir.display().to_string()),
        ("DisplayIcon", exe.display().to_string()),
        ("UninstallString", command.clone()),
        ("QuietUninstallString", command),
        ("InstallDate", install_date()),
    ];
    for (name, value) in strings {
        key.set_string(name, &value).map_err(to_io)?;
    }
    let kilobytes = (PAYLOAD.len() / 1024).try_into().unwrap_or(u32::MAX);
    key.set_u32("EstimatedSize", kilobytes).map_err(to_io)?;
    key.set_u32("NoModify", 1).map_err(to_io)?;
    key.set_u32("NoRepair", 1).map_err(to_io)
}

/// `AAAAMMDD`, como o Windows espera.
fn install_date() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| (elapsed.as_secs() / 86_400) as i64);
    civil_date(days)
}

/// Data civil de um dia contado desde 1970, sem depender de um crate de datas.
fn civil_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}")
}

fn start_menu_link() -> io::Result<PathBuf> {
    Ok(shortcut::start_menu_dir()?.join(format!("{APP_NAME}.lnk")))
}

fn desktop_link() -> io::Result<PathBuf> {
    Ok(shortcut::desktop_dir()?.join(format!("{APP_NAME}.lnk")))
}

fn remove_file_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Remove um valor do registro; já não existir é o resultado desejado.
fn remove_value(key: &str, name: &str) {
    if let Ok(key) = CURRENT_USER.options().write().open(key) {
        let _ = key.remove_value(name);
    }
}

fn to_io(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_date_matches_known_days() {
        assert_eq!(civil_date(0), "19700101");
        assert_eq!(civil_date(20_788), "20261201");
        assert_eq!(civil_date(19_782), "20240229");
    }

    #[test]
    fn versions_are_compared_number_by_number() {
        use std::cmp::Ordering::*;
        assert_eq!(compare_versions("0.1.0", "0.1.1"), Some(Less));
        assert_eq!(compare_versions("0.10.0", "0.9.9"), Some(Greater));
        assert_eq!(compare_versions("1.0", "1.0.0"), Some(Equal));
        assert_eq!(compare_versions("v2.0.0", "1.9.9"), Some(Greater));
        assert_eq!(compare_versions("abc", "1.0.0"), None);
    }

    #[test]
    fn the_payload_is_an_executable() {
        // Vazio só em builds sem o app (testes, clippy).
        assert!(PAYLOAD.is_empty() || PAYLOAD.starts_with(b"MZ"));
    }
}
