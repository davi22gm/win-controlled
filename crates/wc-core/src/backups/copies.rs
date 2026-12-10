//! Onde as cópias ficam: `destino\nome-do-backup\aaaa-mm-dd-hh-mm-ss`.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use super::{ORIGINS, clock::LocalTime, measure, names::ARROW};

/// Sufixo de uma cópia ainda sendo montada.
pub const PARTIAL: &str = ".partial";
/// Indica no fim do nome que a cópia foi pedida à mão.
const MANUAL: char = 'm';

/// A pasta que reúne as cópias de um backup em um destino.
pub fn folder(destination: &Path, name: &str) -> PathBuf {
    destination.join(name.trim())
}

/// O nome da pasta de uma cópia feita em `time`.
pub fn stamp(time: LocalTime, manual: bool) -> String {
    let LocalTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
    } = time;
    let mark = if manual { "m" } else { "" };
    format!("{year:04}-{month:02}-{day:02}-{hour:02}-{minute:02}-{second:02}{mark}")
}

/// Se `name` é a pasta de uma cópia: `aaaa-mm-dd-hh-mm-ss`, com `m` no fim se
/// foi manual.
pub fn is_stamp(name: &str) -> bool {
    const SHAPE: &[u8] = b"0000-00-00-00-00-00";
    let name = name.strip_suffix(MANUAL).unwrap_or(name);
    name.len() == SHAPE.len()
        && name.bytes().zip(SHAPE).all(|(byte, &shape)| {
            if shape == b'-' {
                byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        })
}

/// Quantos bytes as cópias do backup `name` ocupam em `destination`. Um destino
/// inacessível ou algo ilegível é uma falha, e não um total menor.
pub fn stored(destination: &Path, name: &str, cancel: &AtomicBool) -> io::Result<u64> {
    let copies = list(destination, name)?;
    match measure::scan(&copies, cancel) {
        Some(size) if size.unreadable == 0 => Ok(size.bytes),
        _ => Err(io::Error::other("não foi possível ler todas as cópias")),
    }
}

/// As pastas com data no nome. Um link ou junção não conta.
fn list(destination: &Path, name: &str) -> io::Result<Vec<PathBuf>> {
    // Um nome vazio ou com `..` apontaria para fora da pasta do backup.
    if Path::new(name.trim()).file_name() != Some(name.trim().as_ref()) {
        return Err(io::Error::other("nome de backup inválido"));
    }
    fs::metadata(destination)?;
    let entries = match fs::read_dir(folder(destination, name)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut copies = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() && entry.file_name().to_str().is_some_and(is_stamp) {
            copies.push(entry.path());
        }
    }
    Ok(copies)
}

/// Um item que muda de nome dentro das cópias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    pub from: OsString,
    pub to: OsString,
}

/// O resultado de procurar ou renomear nas cópias.
#[derive(Debug, Default)]
pub struct Renamed {
    /// Em quantas cópias há (ou houve) o que renomear.
    pub copies: usize,
    /// Destinos inacessíveis ou em que algo falhou.
    pub failed: Vec<PathBuf>,
}

/// Quantas cópias têm algum dos itens que mudariam de nome. Nada é alterado.
pub fn affected(destinations: &[PathBuf], name: &str, renames: &[Rename]) -> Renamed {
    each_copy(destinations, name, |copy| {
        Ok(renames
            .iter()
            .any(|rename| exists(&copy.join(&rename.from))))
    })
}

/// Renomeia os itens dentro de cada cópia, sem nunca sobrescrever: onde o nome
/// novo já existe, o item fica como está.
pub fn rename_items(destinations: &[PathBuf], name: &str, renames: &[Rename]) -> Renamed {
    each_copy(destinations, name, |copy| rename_in(copy, renames))
}

/// Aplica `act` a cada cópia; ele diz se a cópia conta. A falha em um destino
/// não impede os demais.
fn each_copy(
    destinations: &[PathBuf],
    name: &str,
    act: impl Fn(&Path) -> io::Result<bool>,
) -> Renamed {
    let mut result = Renamed::default();
    for destination in destinations {
        let done = list(destination, name).and_then(|copies| {
            let mut outcome = Ok(());
            for copy in copies {
                match act(&copy) {
                    Ok(counts) => result.copies += usize::from(counts),
                    Err(error) => outcome = Err(error),
                }
            }
            outcome
        });
        if let Err(error) = done {
            crate::log!(
                "não foi possível renomear em {}: {error}",
                destination.display()
            );
            result.failed.push(destination.clone());
        }
    }
    result
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn rename_in(copy: &Path, renames: &[Rename]) -> io::Result<bool> {
    // Primeiro para um nome provisório, para dois itens poderem trocar de nome.
    let mut moved = Vec::new();
    let mut outcome = Ok(());
    for (index, rename) in renames.iter().enumerate() {
        let from = copy.join(&rename.from);
        if !exists(&from) {
            continue;
        }
        let temporary = copy.join(format!(".renaming-{index}"));
        match fs::rename(&from, &temporary) {
            Ok(()) => moved.push((temporary, rename)),
            Err(error) => outcome = Err(error),
        }
    }
    // Os que não têm para onde ir voltam antes de os outros ocuparem os nomes.
    let (blocked, free): (Vec<_>, Vec<_>) = moved
        .into_iter()
        .partition(|(_, rename)| exists(&copy.join(&rename.to)));
    for (temporary, rename) in blocked {
        outcome = outcome.and(fs::rename(temporary, copy.join(&rename.from)));
    }
    let mut done = Vec::new();
    for (temporary, rename) in free {
        match fs::rename(&temporary, copy.join(&rename.to)) {
            Ok(()) => done.push(rename),
            Err(error) => {
                outcome = Err(error);
                outcome = outcome.and(fs::rename(temporary, copy.join(&rename.from)));
            }
        }
    }
    if !done.is_empty() {
        outcome = outcome.and(rename_origins(copy, &done));
    }
    outcome.map(|()| !done.is_empty())
}

/// Leva os nomes novos para a lista de origens da cópia, se ela tiver uma.
fn rename_origins(copy: &Path, done: &[&Rename]) -> io::Result<()> {
    let path = copy.join(ORIGINS);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let updated: String = text
        .lines()
        .map(|line| {
            let renamed = line.split_once(ARROW).and_then(|(name, source)| {
                let rename = done
                    .iter()
                    .find(|rename| rename.from.to_string_lossy() == name)?;
                Some(format!("{}{ARROW}{source}", rename.to.to_string_lossy()))
            });
            format!("{}\n", renamed.as_deref().unwrap_or(line))
        })
        .collect();
    fs::write(path, updated)
}

/// Remove de `folder` o que uma queda deixou pela metade. Só as pastas
/// `data.partial`, criadas pelo próprio app.
pub fn discard_partials(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let partial = entry
            .file_name()
            .to_str()
            .and_then(|name| name.strip_suffix(PARTIAL))
            .is_some_and(is_stamp);
        if partial && entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

/// Apaga as cópias do backup `name` nos `destinations`. Só saem as pastas com
/// data no nome; o que mais houver ali fica. Um destino inacessível é uma falha,
/// para o usuário não pensar que as cópias foram apagadas.
pub fn delete(destinations: &[PathBuf], name: &str) -> io::Result<()> {
    let mut result = Ok(());
    for destination in destinations {
        // Os demais destinos são apagados mesmo que um falhe.
        result = result.and(delete_in(destination, name));
    }
    result
}

fn delete_in(destination: &Path, name: &str) -> io::Result<()> {
    for copy in list(destination, name)? {
        fs::remove_dir_all(copy)?;
    }
    let folder = folder(destination, name);
    if folder.is_dir() {
        discard_partials(&folder)?;
    }
    if folder.is_dir() && fs::read_dir(&folder)?.next().is_none() {
        fs::remove_dir(&folder)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_dated_folders_are_copies() {
        assert!(is_stamp("2026-12-07-20-00-05"));
        assert!(is_stamp("2026-12-07-20-00-05m"));
        for name in ["2026-12-07", "2026-12-07-20-00-005", "2026_12_07_20_00_05"] {
            assert!(!is_stamp(name), "{name}");
        }
    }

    #[test]
    fn items_are_renamed_inside_old_copies_without_overwriting() {
        let dir = std::env::temp_dir().join(format!("wc-backups-rename-{}", std::process::id()));
        let sims = folder(&dir, "Sims");
        let (first, second) = (
            sims.join("2026-12-07-20-00-05"),
            sims.join("2026-12-08-20-00-05m"),
        );
        fs::create_dir_all(first.join("saves")).unwrap();
        fs::write(first.join(ORIGINS), format!("saves{ARROW}C:\\a\\saves\n")).unwrap();
        // Nesta o nome novo já está ocupado.
        fs::create_dir_all(second.join("saves")).unwrap();
        fs::create_dir_all(second.join("sims-saves")).unwrap();

        let destinations = [dir.clone(), dir.join("sem-disco")];
        let renames = [Rename {
            from: "saves".into(),
            to: "sims-saves".into(),
        }];
        assert_eq!(affected(&destinations, "Sims", &renames).copies, 2);
        let result = rename_items(&destinations, "Sims", &renames);
        assert_eq!(result.copies, 1);
        assert_eq!(result.failed, [dir.join("sem-disco")]);
        assert!(first.join("sims-saves").is_dir() && !first.join("saves").exists());
        assert!(
            fs::read_to_string(first.join(ORIGINS))
                .unwrap()
                .starts_with("sims-saves")
        );
        assert!(second.join("saves").is_dir() && second.join("sims-saves").is_dir());

        // Dois itens podem trocar de nome entre si.
        fs::write(first.join("outro"), "o").unwrap();
        let swap = [
            Rename {
                from: "sims-saves".into(),
                to: "outro".into(),
            },
            Rename {
                from: "outro".into(),
                to: "sims-saves".into(),
            },
        ];
        rename_items(std::slice::from_ref(&dir), "Sims", &swap);
        assert!(first.join("outro").is_dir() && first.join("sims-saves").is_file());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn deleting_keeps_what_is_not_a_copy() {
        let dir = std::env::temp_dir().join(format!("wc-backups-copies-{}", std::process::id()));
        let sims = folder(&dir, "Sims");
        fs::create_dir_all(sims.join("2026-12-07-20-00-05").join("saves")).unwrap();
        fs::write(sims.join("anotações.txt"), "x").unwrap();
        let destinations = [dir.clone()];

        fs::write(sims.join("2026-12-07-20-00-05").join("a"), "1234").unwrap();
        let counted = stored(&dir, "Sims", &AtomicBool::new(false)).unwrap();
        assert_eq!(counted, 4);

        delete(&destinations, "Sims").unwrap();
        assert!(!sims.join("2026-12-07-20-00-05").exists());
        assert!(sims.join("anotações.txt").exists());

        fs::remove_file(sims.join("anotações.txt")).unwrap();
        delete(&destinations, "Sims").unwrap();
        assert!(!sims.exists() && dir.exists());

        assert!(delete(&destinations, "..").is_err());
        assert!(delete(&destinations, "").is_err());
        assert!(delete(&[dir.join("sem-disco")], "Sims").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
