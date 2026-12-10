//! Quanto cada backup ocupa em cada destino, guardado para não ser recalculado a
//! cada consulta. Cada cópia soma o que gravou; recalcular substitui o total.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::files;

/// Ao lado dos backups.
pub const FILE_NAME: &str = "usage.toml";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    /// `destino\nome-do-backup`.
    folder: PathBuf,
    bytes: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Document {
    folders: Vec<Record>,
}

#[derive(Debug, Default)]
pub struct Usage {
    /// `None` deixa os totais valendo só enquanto o app está aberto.
    path: Option<PathBuf>,
    document: Document,
}

impl Usage {
    /// Os totais podem ser recalculados, então um arquivo ilegível é descartado.
    pub fn load(path: PathBuf) -> Self {
        let document = match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(io::Error::other),
            Err(error) => Err(error),
        };
        let document = document.unwrap_or_else(|error| {
            if error.kind() != io::ErrorKind::NotFound {
                crate::log!("não foi possível ler o espaço ocupado: {error}");
            }
            Document::default()
        });
        Self {
            path: Some(path),
            document,
        }
    }

    /// `None` enquanto a pasta nunca teve um total.
    pub fn get(&self, folder: &Path) -> Option<u64> {
        self.document
            .folders
            .iter()
            .find(|record| record.folder == folder)
            .map(|record| record.bytes)
    }

    /// Soma o que uma cópia acabou de gravar.
    pub fn add(&mut self, folder: &Path, bytes: u64) {
        let total = self.get(folder).unwrap_or(0).saturating_add(bytes);
        self.set(folder, total);
    }

    /// Troca o total pelo recalculado.
    pub fn set(&mut self, folder: &Path, bytes: u64) {
        self.document
            .folders
            .retain(|record| record.folder != folder);
        self.document.folders.push(Record {
            folder: folder.to_path_buf(),
            bytes,
        });
        self.write();
    }

    pub fn remove(&mut self, folder: &Path) {
        self.document
            .folders
            .retain(|record| record.folder != folder);
        self.write();
    }

    fn write(&self) {
        let Some(path) = &self.path else { return };
        let written = toml::to_string_pretty(&self.document)
            .map_err(io::Error::other)
            .and_then(|text| files::write_atomic(path, &text));
        if let Err(error) = written {
            crate::log!("não foi possível gravar o espaço ocupado: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_add_up_and_a_recount_replaces_the_total() {
        let dir = std::env::temp_dir().join(format!("wc-backups-usage-{}", std::process::id()));
        let path = dir.join(FILE_NAME);
        let folder = Path::new(r"D:\Backups\Sims");

        let mut usage = Usage::load(path.clone());
        assert_eq!(usage.get(folder), None);
        usage.add(folder, 10);
        usage.add(folder, 5);
        assert_eq!(Usage::load(path.clone()).get(folder), Some(15));

        usage.set(folder, 7);
        assert_eq!(Usage::load(path.clone()).get(folder), Some(7));
        usage.remove(folder);
        assert_eq!(Usage::load(path).get(folder), None);
        fs::remove_dir_all(dir).unwrap();
    }
}
