//! A cópia de um backup.
//!
//! Cada cópia é montada em uma pasta `.partial` e só ganha o nome com a data
//! depois que tudo chegou ao disco. Uma queda no meio nunca deixa uma cópia
//! incompleta com cara de completa.

use std::{
    ffi::OsString,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

use super::{Backup, clock::LocalTime, copies};

/// Quantas vezes um arquivo que mudou durante a leitura é copiado de novo.
const ATTEMPTS: usize = 3;

/// O que aconteceu em um destino.
#[derive(Debug)]
pub struct Outcome {
    pub destination: PathBuf,
    /// Os bytes gravados, ou por que não houve cópia.
    pub result: io::Result<u64>,
}

/// Copia `backup` para cada destino. A falha em um não impede os demais.
pub fn run(backup: &Backup, time: LocalTime, manual: bool) -> Vec<Outcome> {
    let stamp = copies::stamp(time, manual);
    backup
        .destinations
        .iter()
        .map(|destination| Outcome {
            destination: destination.clone(),
            result: match backup.problem() {
                // O arquivo de cadastros pode ter sido editado à mão.
                Some(problem) => Err(io::Error::other(format!("cadastro inválido: {problem:?}"))),
                None => copy_to(destination, backup, &stamp),
            },
        })
        .collect()
}

fn copy_to(destination: &Path, backup: &Backup, stamp: &str) -> io::Result<u64> {
    // Um destino que sumiu (disco desconectado) não é recriado.
    fs::metadata(destination).map_err(|error| context(destination, error))?;
    let folder = copies::folder(destination, &backup.name);
    fs::create_dir_all(&folder).map_err(|error| context(&folder, error))?;
    copies::discard_partials(&folder)?;

    let target = folder.join(stamp);
    if target.exists() {
        return Err(context(&target, io::ErrorKind::AlreadyExists.into()));
    }
    let partial = folder.join(format!("{stamp}{}", copies::PARTIAL));
    let copied = copy_sources(&backup.sources, &partial)
        .and_then(|bytes| fs::rename(&partial, &target).map(|()| bytes));
    if copied.is_err()
        && partial.exists()
        && let Err(error) = fs::remove_dir_all(&partial)
    {
        crate::log!("não foi possível remover a cópia incompleta: {error}");
    }
    copied
}

fn copy_sources(sources: &[PathBuf], target: &Path) -> io::Result<u64> {
    fs::create_dir(target)?;
    let mut bytes = 0;
    let mut used: Vec<String> = Vec::new();
    for source in sources {
        let name = unique_name(source, &mut used);
        let metadata = fs::symlink_metadata(source).map_err(|error| context(source, error))?;
        // Aqui um link seria seguido sem querer; o usuário escolhe o original.
        if metadata.is_symlink() {
            return Err(context(source, io::Error::other("é um link ou junção")));
        }
        bytes += copy_item(source, &target.join(name))?;
    }
    Ok(bytes)
}

/// Dois itens de mesmo nome viram `saves` e `saves (2)`.
fn unique_name(source: &Path, used: &mut Vec<String>) -> OsString {
    // A raiz de um disco não tem nome.
    let original = source.file_name().map_or_else(
        || {
            let root = source.to_string_lossy().replace([':', '\\', '/'], "");
            OsString::from(format!("disco {root}"))
        },
        OsString::from,
    );
    let mut name = original.clone();
    let mut number = 2;
    while used.contains(&name.to_string_lossy().to_lowercase()) {
        name = original.clone();
        name.push(format!(" ({number})"));
        number += 1;
    }
    used.push(name.to_string_lossy().to_lowercase());
    name
}

/// Copia um arquivo ou uma pasta inteira. Links e junções de dentro das pastas
/// ficam de fora.
fn copy_item(source: &Path, target: &Path) -> io::Result<u64> {
    let metadata = fs::symlink_metadata(source).map_err(|error| context(source, error))?;
    if metadata.is_file() {
        return copy_file(source, target).map_err(|error| context(source, error));
    }
    if !metadata.is_dir() {
        return Ok(0);
    }
    fs::create_dir(target).map_err(|error| context(target, error))?;
    let mut bytes = 0;
    for entry in fs::read_dir(source).map_err(|error| context(source, error))? {
        let entry = entry.map_err(|error| context(source, error))?;
        bytes += copy_item(&entry.path(), &target.join(entry.file_name()))?;
    }
    Ok(bytes)
}

/// Copia e espera chegar ao disco. Se o original mudar durante a leitura, como
/// um save sendo gravado pelo jogo, copia de novo.
fn copy_file(source: &Path, target: &Path) -> io::Result<u64> {
    for _ in 0..ATTEMPTS {
        let mut input = File::open(source)?;
        let before = input.metadata()?;
        let mut output = File::create(target)?;
        let bytes = io::copy(&mut input, &mut output)?;
        let after = fs::metadata(source)?;
        let modified = before.modified()?;
        if bytes == after.len() && modified == after.modified()? {
            output.set_modified(modified)?;
            output.sync_all()?;
            return Ok(bytes);
        }
    }
    Err(io::Error::other("o arquivo não parou de mudar"))
}

/// O erro com o caminho em que aconteceu.
fn context(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_is_complete_or_does_not_exist() {
        let dir = std::env::temp_dir().join(format!("wc-backups-run-{}", std::process::id()));
        let (first, second) = (dir.join("a").join("saves"), dir.join("b").join("saves"));
        let destination = dir.join("destino");
        for path in [&first.join("vazia"), &second, &destination] {
            fs::create_dir_all(path).unwrap();
        }
        fs::write(first.join("slot1"), "12345").unwrap();
        fs::write(second.join("slot2"), "123").unwrap();

        let mut backup = Backup {
            name: "Sims".into(),
            sources: vec![first, second],
            destinations: vec![destination.clone(), dir.join("sem-disco")],
            ..Backup::default()
        };
        let time = LocalTime {
            year: 2026,
            month: 12,
            day: 7,
            hour: 20,
            minute: 0,
            second: 5,
        };
        let folder = destination.join("Sims");
        fs::create_dir_all(folder.join("2020-01-01-00-00-00.partial")).unwrap();

        let outcomes = run(&backup, time, true);
        assert_eq!(*outcomes[0].result.as_ref().unwrap(), 8);
        assert!(outcomes[1].result.is_err());
        assert!(!dir.join("sem-disco").exists());
        let copy = folder.join("2026-12-07-20-00-05m");
        assert_eq!(
            fs::read_to_string(copy.join("saves").join("slot1")).unwrap(),
            "12345"
        );
        assert!(copy.join("saves").join("vazia").is_dir());
        assert!(copy.join("saves (2)").join("slot2").is_file());
        // A sobra de uma queda anterior foi limpa.
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);

        // Um item que sumiu invalida a cópia inteira.
        backup.sources.push(dir.join("nada"));
        assert!(run(&backup, time, false)[0].result.is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
