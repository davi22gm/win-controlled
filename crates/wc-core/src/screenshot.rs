//! Os prints de tela: onde ficam e quais há.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use crate::hub::Screen;

/// Quem captura a tela, fornecido por quem monta o app. Pode demorar.
pub trait ScreenCapture: Send + Sync {
    /// A pasta usada enquanto o usuário não escolhe outra.
    fn default_folder(&self) -> Option<PathBuf>;
    /// Grava um PNG do monitor `area` em `folder` e devolve o arquivo.
    fn capture(&self, area: Screen, folder: &Path) -> io::Result<PathBuf>;
}

/// Um nome livre para um print feito em `moment` ("2026-12-07 23-10-05").
pub fn free_path(folder: &Path, moment: &str) -> PathBuf {
    let mut path = folder.join(format!("Print {moment}.png"));
    let mut number = 2;
    while path.exists() {
        path = folder.join(format!("Print {moment} ({number}).png"));
        number += 1;
    }
    path
}

/// As imagens PNG da pasta, a mais nova primeiro. Uma pasta que ainda não existe
/// não tem nenhuma.
pub fn list(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut found: Vec<(SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        })
        .filter_map(|path| {
            let data = fs::metadata(&path).ok()?;
            data.is_file()
                .then(|| (data.modified().unwrap_or(SystemTime::UNIX_EPOCH), path))
        })
        .collect();
    found.sort_by(|a, b| b.cmp(a));
    Ok(found.into_iter().map(|(_, path)| path).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_do_not_repeat_and_only_images_are_listed() {
        let folder = std::env::temp_dir().join(format!("wc-shots-{}", std::process::id()));
        assert!(list(&folder).unwrap().is_empty());
        fs::create_dir_all(&folder).unwrap();
        let first = free_path(&folder, "agora");
        fs::write(&first, "").unwrap();
        let second = free_path(&folder, "agora");
        assert!(second.ends_with("Print agora (2).png"));
        fs::write(folder.join("notas.txt"), "").unwrap();
        assert_eq!(list(&folder).unwrap(), [first]);
        fs::remove_dir_all(folder).unwrap();
    }
}
