//! Os backups cadastrados e o arquivo que os guarda. Veio do Backup-E.
//!
//! Não confundir com [`crate::backup`], que exporta as configurações do app.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::files;
use usage::Usage;

pub mod clock;
pub mod copies;
pub mod cron;
pub mod measure;
mod names;
pub mod run;
pub mod usage;

pub use names::ORIGINS;

/// Ao lado das preferências.
pub const FILE_NAME: &str = "backups.toml";
/// Todo dia às 20h.
pub const DEFAULT_SCHEDULE: &str = "0 20 * * *";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Backup {
    pub name: String,
    /// Pastas e arquivos a copiar.
    pub sources: Vec<PathBuf>,
    /// Onde guardar; cada uma receberá uma cópia completa.
    pub destinations: Vec<PathBuf>,
    /// Expressão cron de cinco partes.
    pub schedule: String,
    /// Inativo, não roda no intervalo.
    pub enabled: bool,
    /// O codinome de cada item que precisa se distinguir na cópia.
    /// Tabela no TOML: deve ser o último campo.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub codenames: BTreeMap<PathBuf, String>,
}

impl Default for Backup {
    fn default() -> Self {
        Self {
            name: String::new(),
            sources: Vec::new(),
            destinations: Vec::new(),
            schedule: DEFAULT_SCHEDULE.into(),
            enabled: true,
            codenames: BTreeMap::new(),
        }
    }
}

/// O que impede um backup de ser salvo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Name,
    /// O nome vira uma pasta nos destinos.
    NameInvalid,
    Sources,
    /// O codinome faz parte de um nome de pasta ou arquivo.
    CodenameInvalid,
    /// Dois itens ficariam com o mesmo nome.
    CodenameRepeated,
    Destinations,
    /// Uma cópia dentro do que é copiado cresceria sem parar.
    DestinationInsideSource,
    Schedule,
}

impl Backup {
    /// O primeiro problema, na ordem do formulário.
    pub fn problem(&self) -> Option<Problem> {
        let inside = |destination: &PathBuf| {
            self.sources
                .iter()
                .any(|source| contains(source, destination))
        };
        if self.name.trim().is_empty() {
            Some(Problem::Name)
        } else if !is_folder_name(self.name.trim()) {
            Some(Problem::NameInvalid)
        } else if self.sources.is_empty() {
            Some(Problem::Sources)
        } else if self
            .sources
            .iter()
            .filter_map(|source| self.codename(source))
            .any(|codename| !is_folder_name(&format!("{codename}-x")))
        {
            Some(Problem::CodenameInvalid)
        } else if self.codenames_repeat() {
            Some(Problem::CodenameRepeated)
        } else if self.destinations.is_empty() {
            Some(Problem::Destinations)
        } else if self.destinations.iter().any(inside) {
            Some(Problem::DestinationInsideSource)
        } else if !cron::is_valid(&self.schedule) {
            Some(Problem::Schedule)
        } else {
            None
        }
    }
}

/// Se o Windows aceita `name` como nome de pasta.
fn is_folder_name(name: &str) -> bool {
    let device = name.split('.').next().unwrap_or_default().trim_end();
    let device = device.to_ascii_uppercase();
    let numbered = |prefix| {
        device
            .strip_prefix(prefix)
            .is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()))
    };
    !(name.ends_with('.')
        || name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])
        || name.chars().any(char::is_control)
        || ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str())
        || numbered("COM")
        || numbered("LPT"))
}

/// Se `path` é `parent` ou está dentro dele, sem diferenciar maiúsculas, como o
/// Windows.
pub fn contains(parent: &Path, path: &Path) -> bool {
    let lower = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    lower(path).starts_with(lower(parent))
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Document {
    backups: Vec<Backup>,
}

/// O arquivo com os backups.
#[derive(Debug, Default)]
pub struct Library {
    /// `None` quando não há onde gravar sem arriscar o que já existe.
    path: Option<PathBuf>,
}

impl Library {
    /// Lê o arquivo. Um que não pôde ser entendido é preservado ao lado antes de
    /// qualquer regravação; se nem isso der, nada é gravado por cima dele.
    pub fn load(path: PathBuf) -> (Self, Vec<Backup>) {
        let error = match fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<Document>(&text) {
                Ok(document) => return (Self { path: Some(path) }, document.backups),
                Err(error) => error.to_string(),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return (Self { path: Some(path) }, Vec::new());
            }
            Err(error) => error.to_string(),
        };
        crate::log!("não foi possível ler os backups: {error}");
        let preserved = fs::copy(&path, files::spare_path(&path, "invalid"))
            .inspect_err(|error| crate::log!("não foi possível preservar os backups: {error}"));
        let path = preserved.is_ok().then_some(path);
        (Self { path }, Vec::new())
    }

    /// Os totais de espaço, guardados ao lado deste arquivo.
    pub fn usage(&self) -> Usage {
        self.path
            .as_deref()
            .map(|path| Usage::load(path.with_file_name(usage::FILE_NAME)))
            .unwrap_or_default()
    }

    pub fn save(&self, backups: &[Backup]) -> io::Result<()> {
        let path = self
            .path
            .as_deref()
            .ok_or_else(|| io::Error::other("sem arquivo para gravar"))?;
        let document = Document {
            backups: backups.to_vec(),
        };
        let text = toml::to_string_pretty(&document).map_err(io::Error::other)?;
        files::write_atomic(path, &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn complete() -> Backup {
        Backup {
            name: "Saves do The Sims".into(),
            sources: vec![PathBuf::from(r"C:\Jogos\Sims\saves")],
            destinations: vec![PathBuf::from(r"D:\Backups")],
            ..Backup::default()
        }
    }

    #[test]
    fn an_incomplete_backup_says_what_is_missing() {
        assert_eq!(Backup::default().problem(), Some(Problem::Name));
        assert_eq!(complete().problem(), None);

        let inside = Backup {
            destinations: vec![PathBuf::from(r"c:\jogos\sims\SAVES\copia")],
            ..complete()
        };
        assert_eq!(inside.problem(), Some(Problem::DestinationInsideSource));

        for name in ["..", "a/b", "saves:1", "fim.", "con", "COM1.txt"] {
            let named = Backup {
                name: name.into(),
                ..complete()
            };
            assert_eq!(named.problem(), Some(Problem::NameInvalid), "{name}");
        }

        let wrong = Backup {
            schedule: "0 99 * * *".into(),
            ..complete()
        };
        assert_eq!(wrong.problem(), Some(Problem::Schedule));
    }

    #[test]
    fn saved_backups_are_loaded_back_and_a_broken_file_is_preserved() {
        let dir = std::env::temp_dir().join(format!("wc-backups-library-{}", std::process::id()));
        let path = dir.join(FILE_NAME);
        let (library, loaded) = Library::load(path.clone());
        assert!(loaded.is_empty());

        let mut named = complete();
        named
            .codenames
            .insert(named.sources[0].clone(), "sims".into());
        library.save(&[named.clone(), complete()]).unwrap();
        assert_eq!(Library::load(path.clone()).1, [named, complete()]);

        fs::write(&path, "???").unwrap();
        assert!(Library::load(path.clone()).1.is_empty());
        let preserved = path.with_extension("toml.invalid");
        assert_eq!(fs::read_to_string(preserved).unwrap(), "???");
        fs::remove_dir_all(dir).unwrap();
    }
}
