//! Utilidades de manutenção: reiniciar o áudio e a rede e limpar caches.
//!
//! Este crate só decide o que fazer e mexe em pastas; quem pede permissão de
//! administrador e roda os comandos do Windows é quem monta o app (`Elevate`).

use std::{
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
};

/// Roda `cmd.exe` como administrador com os argumentos dados e devolve o código
/// de saída. Falha também quando o usuário recusa a permissão.
pub type Elevate<'a> = dyn Fn(&str) -> io::Result<u32> + 'a;

/// O que as utilidades pedem ao sistema. `scan_cache` e `clean_cache` varrem
/// pastas, e as ações abaixo pedem permissão de administrador: todas podem
/// demorar.
pub trait Utilities: Send + Sync {
    /// As pastas de cache que existem e quanto cada uma ocupa.
    fn scan_cache(&self) -> Vec<CacheFolder>;
    /// Esvazia as pastas dos tipos pedidos.
    fn clean_cache(&self, kinds: &[CacheKind]) -> CleanReport;
    fn reset_audio(&self) -> io::Result<()>;
    fn reset_network(&self) -> io::Result<()>;
}

// --- Comandos do Windows ---------------------------------------------------

/// Um comando do Windows. Um passo `required` que falha faz o conjunto falhar.
#[derive(Debug, Clone, Copy)]
pub struct Step {
    pub command: &'static str,
    pub required: bool,
}

const fn step(command: &'static str, required: bool) -> Step {
    Step { command, required }
}

/// Reinicia os serviços de áudio do Windows, que cuidam dos drivers de som, e
/// confere que voltaram a rodar.
pub const AUDIO: [Step; 5] = [
    step("net stop audiosrv /y", false),
    step("net stop AudioEndpointBuilder /y", false),
    step("net start AudioEndpointBuilder", false),
    step("net start audiosrv", false),
    step("sc query audiosrv | find \"RUNNING\"", true),
];

/// Renova a conexão e restaura a pilha de rede. O `release` e o `renew` falham
/// sem rede, e o IPv6 pode nem estar instalado: por isso não são obrigatórios.
pub const NETWORK: [Step; 8] = [
    step("ipconfig /release", false),
    step("ipconfig /flushdns", true),
    step("ipconfig /renew", false),
    step("arp -d *", false),
    step("netsh winsock reset", true),
    step("netsh int ip reset", true),
    step("netsh int ipv6 reset", false),
    step("ipconfig /registerdns", false),
];

/// A linha de comando do `cmd.exe` que roda os passos em ordem e sai com 1 se
/// algum obrigatório falhou.
pub fn script(steps: &[Step]) -> String {
    let mut text = String::from("set e=0");
    for step in steps {
        if step.required {
            let _ = write!(text, "& ({} >nul 2>&1 || set e=1)", step.command);
        } else {
            let _ = write!(text, "& ({} >nul 2>&1)", step.command);
        }
    }
    text.push_str("& exit !e!");
    command_line(&text)
}

/// `/s` faz o `cmd` tirar só as aspas de fora, e `/v:on` deixa `!e!` valer na
/// hora de rodar.
fn command_line(script: &str) -> String {
    format!("/d /s /v:on /c \"{script}\"")
}

fn run_steps(steps: &[Step], elevate: &Elevate) -> io::Result<()> {
    match elevate(&script(steps))? {
        0 => Ok(()),
        code => Err(io::Error::other(format!(
            "o Windows terminou os comandos com o código {code}"
        ))),
    }
}

pub fn reset_audio(elevate: &Elevate) -> io::Result<()> {
    run_steps(&AUDIO, elevate)
}

pub fn reset_network(elevate: &Elevate) -> io::Result<()> {
    run_steps(&NETWORK, elevate)
}

// --- Cache -----------------------------------------------------------------

/// Onde ficam as pastas que o Windows cria para o usuário e para o sistema.
#[derive(Debug, Clone)]
pub struct Roots {
    /// A pasta do Windows, em geral `C:\Windows`.
    pub windows: PathBuf,
    /// `%LOCALAPPDATA%`.
    pub local_app_data: Option<PathBuf>,
    /// `%TEMP%`.
    pub temp: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheKind {
    UserTemp,
    WindowsTemp,
    Prefetch,
    WindowsUpdate,
    ErrorReports,
    CrashDumps,
    Shaders,
    WebCache,
}

impl CacheKind {
    pub const ALL: [Self; 8] = [
        Self::UserTemp,
        Self::WindowsTemp,
        Self::Prefetch,
        Self::WindowsUpdate,
        Self::ErrorReports,
        Self::CrashDumps,
        Self::Shaders,
        Self::WebCache,
    ];

    /// O Windows só deixa um administrador esvaziar essa pasta.
    pub const fn needs_admin(self) -> bool {
        matches!(
            self,
            Self::WindowsTemp | Self::Prefetch | Self::WindowsUpdate
        )
    }

    /// As pastas do tipo. Uma raiz de disco nunca entra: `TEMP=C:\` esvaziaria
    /// o disco inteiro.
    fn paths(self, roots: &Roots) -> Vec<PathBuf> {
        let local = |parts: &[&str]| {
            roots.local_app_data.as_ref().map(|base| {
                parts
                    .iter()
                    .fold(base.clone(), |path, part| path.join(part))
            })
        };
        let windows = |parts: &[&str]| {
            Some(
                parts
                    .iter()
                    .fold(roots.windows.clone(), |path, part| path.join(part)),
            )
        };
        let found: Vec<Option<PathBuf>> = match self {
            Self::UserTemp => vec![Some(roots.temp.clone())],
            Self::WindowsTemp => vec![windows(&["Temp"])],
            Self::Prefetch => vec![windows(&["Prefetch"])],
            Self::WindowsUpdate => vec![windows(&["SoftwareDistribution", "Download"])],
            Self::ErrorReports => vec![local(&["Microsoft", "Windows", "WER"])],
            Self::CrashDumps => vec![local(&["CrashDumps"])],
            Self::Shaders => vec![
                local(&["D3DSCache"]),
                local(&["NVIDIA", "DXCache"]),
                local(&["NVIDIA", "GLCache"]),
                local(&["AMD", "DxCache"]),
            ],
            Self::WebCache => vec![local(&["Microsoft", "Windows", "INetCache"])],
        };
        found
            .into_iter()
            .flatten()
            .filter(|path| path.parent().is_some())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheFolder {
    pub kind: CacheKind,
    /// As pastas que existem.
    pub paths: Vec<PathBuf>,
    /// O que foi possível medir.
    pub bytes: u64,
    /// Parte do conteúdo não pôde ser lida sem administrador.
    pub restricted: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Measure {
    pub bytes: u64,
    pub files: u64,
    pub restricted: bool,
}

/// O tamanho do que há dentro de `root`, sem seguir atalhos. Uma pasta que não
/// existe tem tamanho zero.
pub fn measure(root: &Path) -> Measure {
    let mut found = Measure::default();
    let mut pending = vec![root.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                found.restricted = true;
                continue;
            }
        };
        for entry in entries.filter_map(Result::ok) {
            let Ok(kind) = entry.file_type() else {
                found.restricted = true;
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                pending.push(entry.path());
            } else if let Ok(data) = entry.metadata() {
                found.bytes += data.len();
                found.files += 1;
            } else {
                found.restricted = true;
            }
        }
    }
    found
}

/// As pastas de cache que existem neste computador.
pub fn scan(roots: &Roots) -> Vec<CacheFolder> {
    CacheKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let paths: Vec<PathBuf> = kind
                .paths(roots)
                .into_iter()
                .filter(|path| path.exists())
                .collect();
            if paths.is_empty() {
                return None;
            }
            let (mut bytes, mut restricted) = (0, false);
            for path in &paths {
                let size = measure(path);
                bytes += size.bytes;
                restricted |= size.restricted;
            }
            Some(CacheFolder {
                kind,
                paths,
                bytes,
                restricted,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub bytes: u64,
    pub files: u64,
    /// O que está em uso ou protegido e ficou.
    pub skipped: u64,
}

/// Apaga o que há dentro de `root`, mas não a pasta em si. Atalhos são
/// removidos sem tocar no destino, e o que está em uso é deixado.
pub fn clean_inside(root: &Path) -> Cleaned {
    let mut cleaned = Cleaned::default();
    clean_folder(root, &mut cleaned);
    cleaned
}

fn clean_folder(folder: &Path, cleaned: &mut Cleaned) {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(_) => {
            cleaned.skipped += 1;
            return;
        }
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            cleaned.skipped += 1;
            continue;
        };
        if kind.is_dir() && !kind.is_symlink() {
            clean_folder(&path, cleaned);
            // Só some se ficou vazia; o que a impediu já foi contado.
            let _ = fs::remove_dir(&path);
        } else {
            let size = if kind.is_symlink() {
                0
            } else {
                entry.metadata().map_or(0, |data| data.len())
            };
            if remove(&path, kind.is_dir()) {
                cleaned.bytes += size;
                cleaned.files += 1;
            } else {
                cleaned.skipped += 1;
            }
        }
    }
}

/// Remove um arquivo ou o atalho para uma pasta; tira o "somente leitura" se
/// for isso que impede.
#[allow(clippy::permissions_set_readonly_false)] // Só roda no Windows.
fn remove(path: &Path, folder_link: bool) -> bool {
    let delete = || {
        if folder_link {
            fs::remove_dir(path)
        } else {
            fs::remove_file(path)
        }
    };
    // Antivírus e indexador seguram um arquivo novo por instantes.
    for attempt in 0..3 {
        match delete() {
            Ok(()) => return true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return false,
            Err(_) => {}
        }
        if attempt == 0
            && let Ok(data) = fs::symlink_metadata(path)
            && data.permissions().readonly()
        {
            let mut permissions = data.permissions();
            permissions.set_readonly(false);
            let _ = fs::set_permissions(path, permissions);
            continue;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    false
}

/// O resultado de uma limpeza.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CleanReport {
    /// Quanto espaço foi liberado.
    pub freed: u64,
    /// Itens que estavam em uso e ficaram.
    pub skipped: u64,
    pub system: SystemPass,
}

/// As pastas que exigem administrador.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SystemPass {
    /// Não havia nada a limpar nelas.
    #[default]
    NotNeeded,
    Done,
    /// O usuário recusou a permissão, ou o Windows não a deu.
    Declined,
}

/// Esvazia as pastas de `kinds`. As do usuário são limpas aqui mesmo; as do sistema,
/// só se sobrou algo nelas, e então com uma única permissão de administrador.
pub fn clean(roots: &Roots, kinds: &[CacheKind], elevate: &Elevate) -> CleanReport {
    let mut report = CleanReport::default();
    let mut system = Vec::new();
    for &kind in kinds {
        for path in kind.paths(roots) {
            let cleaned = clean_inside(&path);
            report.freed += cleaned.bytes;
            if kind.needs_admin() {
                system.push(path);
            } else {
                report.skipped += cleaned.skipped;
            }
        }
    }

    // O que ainda tem algo, ou que não se consegue nem ler.
    let left: Vec<(PathBuf, Measure)> = system
        .into_iter()
        .filter(|path| path.exists())
        .map(|path| {
            let size = measure(&path);
            (path, size)
        })
        .filter(|(_, size)| size.files > 0 || size.restricted)
        .collect();
    if left.is_empty() {
        return report;
    }

    let paths: Vec<&Path> = left.iter().map(|(path, _)| path.as_path()).collect();
    let Some(script) = system_script(&paths) else {
        crate::log!("caminho inválido para a limpeza do sistema");
        report.system = SystemPass::Declined;
        return report;
    };
    match elevate(&script) {
        Ok(_) => {
            report.system = SystemPass::Done;
            let before: u64 = left.iter().map(|(_, size)| size.bytes).sum();
            let after: Vec<Measure> = paths.iter().map(|path| measure(path)).collect();
            report.freed += before.saturating_sub(after.iter().map(|size| size.bytes).sum());
            report.skipped += after.iter().map(|size| size.files).sum::<u64>();
        }
        Err(error) => {
            crate::log!("a limpeza das pastas do sistema não foi feita: {error}");
            report.system = SystemPass::Declined;
        }
    }
    report
}

/// Os comandos que esvaziam `paths`, ou `None` se um caminho não pode ir entre
/// aspas num comando com permissão de administrador.
fn system_script(paths: &[&Path]) -> Option<String> {
    let mut text = String::new();
    for path in paths {
        let path = path.to_str()?;
        let valid = !path.is_empty()
            && !path.ends_with('\\')
            && !path
                .chars()
                .any(|letter| matches!(letter, '"' | '%' | '!' | '^' | '&') || letter.is_control());
        if !valid {
            return None;
        }
        if !text.is_empty() {
            text.push('&');
        }
        // Os arquivos, em todas as subpastas; depois as subpastas. O `for` vai
        // entre parênteses para o `&` seguinte não entrar no laço.
        let _ = write!(
            text,
            "del /f /s /q \"{path}\\*\" >nul 2>&1& (for /d %d in (\"{path}\\*\") do rd /s /q \"%d\" >nul 2>&1)"
        );
    }
    Some(command_line(&text))
}

/// "1,5 GB" ou "1.5 GB"; os bytes sem casa decimal.
pub fn format_size(bytes: u64, comma: bool) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        return format!("{bytes} B");
    }
    let number = format!("{value:.1}");
    let number = if comma {
        number.replace('.', ",")
    } else {
        number
    };
    format!("{number} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn temporary(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("wc-utilities-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn sizes_are_written_in_the_readers_style() {
        assert_eq!(format_size(0, true), "0 B");
        assert_eq!(format_size(1023, false), "1023 B");
        assert_eq!(format_size(1536, true), "1,5 KB");
        assert_eq!(format_size(1536, false), "1.5 KB");
        assert_eq!(format_size(5 * 1024 * 1024 * 1024, false), "5.0 GB");
        assert_eq!(format_size(u64::MAX, false), "16777216.0 TB");
    }

    #[test]
    fn the_script_fails_only_when_a_required_step_fails() {
        let text = script(&[step("um", false), step("dois", true)]);
        assert_eq!(
            text,
            "/d /s /v:on /c \"set e=0& (um >nul 2>&1)& (dois >nul 2>&1 || set e=1)& exit !e!\""
        );
    }

    #[test]
    fn the_resets_report_the_exit_code() {
        let seen = RefCell::new(String::new());
        let elevate = |arguments: &str| {
            *seen.borrow_mut() = arguments.to_owned();
            Ok(0)
        };
        reset_network(&elevate).unwrap();
        let text = seen.borrow().clone();
        for command in [
            "ipconfig /flushdns",
            "netsh winsock reset",
            "netsh int ip reset",
        ] {
            assert!(text.contains(command), "{command}");
        }
        assert!(reset_audio(&|_: &str| Ok(1)).is_err());
        assert!(reset_audio(&|_: &str| Err(io::Error::other("recusado"))).is_err());
    }

    #[test]
    fn cleaning_empties_the_folder_and_keeps_the_folder() {
        let root = temporary("clean");
        fs::create_dir_all(root.join("a").join("b")).unwrap();
        fs::write(root.join("um.tmp"), [0; 100]).unwrap();
        fs::write(root.join("a").join("dois.tmp"), [0; 50]).unwrap();
        let readonly = root.join("a").join("b").join("lido.tmp");
        fs::write(&readonly, [0; 10]).unwrap();
        let mut permissions = fs::metadata(&readonly).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&readonly, permissions).unwrap();

        let size = measure(&root);
        assert_eq!((size.bytes, size.files, size.restricted), (160, 3, false));

        let cleaned = clean_inside(&root);
        assert_eq!((cleaned.bytes, cleaned.files, cleaned.skipped), (160, 3, 0));
        // Uma pasta vazia pode ficar por instantes, enquanto o Windows termina de apagar.
        assert_eq!(measure(&root).files, 0);
        assert!(root.exists());
        // Uma pasta que não existe não é problema.
        assert_eq!(clean_inside(&root.join("nada")), Cleaned::default());
        assert_eq!(measure(&root.join("nada")), Measure::default());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_scan_lists_only_existing_folders() {
        let base = temporary("scan");
        let (windows, local, temp) = (base.join("win"), base.join("local"), base.join("temp"));
        fs::create_dir_all(windows.join("Prefetch")).unwrap();
        fs::create_dir_all(local.join("CrashDumps")).unwrap();
        fs::create_dir_all(&temp).unwrap();
        fs::write(temp.join("x"), [0; 7]).unwrap();
        let roots = Roots {
            windows,
            local_app_data: Some(local),
            temp,
        };
        let kinds: Vec<(CacheKind, u64)> = scan(&roots)
            .into_iter()
            .map(|folder| (folder.kind, folder.bytes))
            .collect();
        assert_eq!(
            kinds,
            [
                (CacheKind::UserTemp, 7),
                (CacheKind::Prefetch, 0),
                (CacheKind::CrashDumps, 0)
            ]
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn system_folders_are_cleaned_only_when_something_is_left() {
        let base = temporary("system");
        let (windows, temp) = (base.join("win"), base.join("temp"));
        fs::create_dir_all(&temp).unwrap();
        fs::create_dir_all(windows.join("Temp")).unwrap();
        fs::write(temp.join("x"), [0; 30]).unwrap();
        let roots = Roots {
            windows: windows.clone(),
            local_app_data: None,
            temp,
        };

        // O que o app alcança sozinho não pede permissão.
        fs::write(windows.join("Temp").join("y"), [0; 5]).unwrap();
        let calls = RefCell::new(Vec::new());
        let ask = |arguments: &str| {
            calls.borrow_mut().push(arguments.to_owned());
            Ok(0)
        };
        // Só a pasta pedida é esvaziada.
        let report = clean(&roots, &[CacheKind::Prefetch], &ask);
        assert_eq!(report.freed, 0);
        assert!(roots.temp.join("x").exists());

        let report = clean(&roots, &CacheKind::ALL, &ask);
        assert_eq!((report.freed, report.system), (35, SystemPass::NotNeeded));
        assert!(calls.borrow().is_empty());

        // Um arquivo aberto sem compartilhamento resiste ao app e vai para o
        // administrador, com uma só chamada.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            let locked = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .share_mode(0)
                .open(windows.join("Temp").join("z"))
                .unwrap();
            let report = clean(&roots, &CacheKind::ALL, &ask);
            assert_eq!(report.system, SystemPass::Done);
            // Um arquivo recém-apagado pode ainda constar por instantes.
            assert!(report.skipped >= 1);
            assert_eq!(calls.borrow().len(), 1);
            let refuse = |_: &str| Err(io::Error::other("recusado"));
            assert_eq!(
                clean(&roots, &CacheKind::ALL, &refuse).system,
                SystemPass::Declined
            );
            drop(locked);
        }
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn the_system_script_refuses_paths_that_break_the_quotes() {
        let good = Path::new("C:\\Windows\\Temp");
        let script = system_script(&[good, Path::new("C:\\Windows\\Prefetch")]).unwrap();
        assert!(script.starts_with("/d /s /v:on /c \"del /f /s /q \"C:\\Windows\\Temp\\*\""));
        assert!(script.contains("& (for /d %d in (\"C:\\Windows\\Temp\\*\") do rd /s /q \"%d\""));
        assert!(script.contains("&del /f /s /q \"C:\\Windows\\Prefetch\\*\""));
        for bad in ["C:\\a\"b", "C:\\50%", "C:\\a&b", "C:\\x\\", ""] {
            assert!(system_script(&[good, Path::new(bad)]).is_none(), "{bad}");
        }
    }
}
