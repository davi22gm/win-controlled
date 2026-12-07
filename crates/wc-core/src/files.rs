//! Gravação que resiste a quedas e preservação de arquivos que não puderam ser
//! lidos.

use std::{
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
};

/// Grava em um arquivo temporário, espera o conteúdo chegar ao disco e só então
/// o põe no lugar. Uma queda deixa o arquivo anterior ou o novo, nunca um vazio.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("toml.tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)
}

/// Um nome livre ao lado do arquivo: `x.toml.invalid`, `x.toml.invalid2`...
/// Uma cópia preservada antes nunca é sobrescrita.
pub fn spare_path(path: &Path, label: &str) -> PathBuf {
    let mut spare = path.with_extension(format!("toml.{label}"));
    let mut number = 2;
    while spare.exists() {
        spare = path.with_extension(format!("toml.{label}{number}"));
        number += 1;
    }
    spare
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_replaces_the_file_and_spare_names_do_not_repeat() {
        let dir = std::env::temp_dir().join(format!("win-controlled-files-{}", std::process::id()));
        let path = dir.join("a.toml");
        write_atomic(&path, "um").unwrap();
        write_atomic(&path, "dois").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "dois");

        let first = spare_path(&path, "invalid");
        assert_eq!(first, dir.join("a.toml.invalid"));
        fs::write(&first, "").unwrap();
        assert_eq!(spare_path(&path, "invalid"), dir.join("a.toml.invalid2"));
        fs::remove_dir_all(dir).unwrap();
    }
}
