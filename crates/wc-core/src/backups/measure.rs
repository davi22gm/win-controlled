//! Tamanho do que será copiado, velocidade do destino e tempo estimado.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use super::contains;

/// Quanto o teste de velocidade grava no destino.
const SAMPLE_BYTES: usize = 32 * 1024 * 1024;
const CHUNK_BYTES: usize = 1024 * 1024;
/// Custo aproximado de abrir e criar cada arquivo, além dos bytes.
const PER_FILE: Duration = Duration::from_millis(4);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Size {
    pub bytes: u64,
    pub files: u64,
    /// Itens que não puderam ser lidos e ficaram fora da soma.
    pub unreadable: u64,
}

/// Soma pastas e arquivos. Links e junções não são seguidos, e o que está dentro
/// de outro item da lista conta uma vez. `None` se `cancel` for ligado.
pub fn scan(sources: &[PathBuf], cancel: &AtomicBool) -> Option<Size> {
    let covered = |index: usize, source: &Path| {
        sources.iter().enumerate().any(|(other, parent)| {
            // De dois iguais, só o primeiro conta.
            other != index
                && contains(parent, source)
                && (other < index || !contains(source, parent))
        })
    };
    let mut pending: Vec<PathBuf> = sources
        .iter()
        .enumerate()
        .filter(|(index, source)| !covered(*index, source))
        .map(|(_, source)| source.clone())
        .collect();

    let mut size = Size::default();
    while let Some(path) = pending.pop() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_file() => {
                size.bytes += metadata.len();
                size.files += 1;
            }
            Ok(metadata) if metadata.is_dir() => match fs::read_dir(&path) {
                Ok(entries) => {
                    for entry in entries {
                        match entry {
                            Ok(entry) => pending.push(entry.path()),
                            Err(_) => size.unreadable += 1,
                        }
                    }
                }
                Err(_) => size.unreadable += 1,
            },
            Ok(_) => {}
            Err(_) => size.unreadable += 1,
        }
    }
    Some(size)
}

/// Bytes por segundo gravados em `dir`, medidos com um arquivo temporário que é
/// apagado em seguida.
pub fn write_speed(dir: &Path) -> io::Result<f64> {
    let path = dir.join(format!(".WinControlled-speed-{}.tmp", std::process::id()));
    // Nunca sobrescreve um arquivo que já exista.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    let chunk = noise(CHUNK_BYTES);
    let started = Instant::now();
    let written = (0..SAMPLE_BYTES / CHUNK_BYTES)
        .try_for_each(|_| file.write_all(&chunk))
        .and_then(|()| file.sync_all());
    let elapsed = started.elapsed();
    drop(file);
    let removed = fs::remove_file(&path);
    written.and(removed)?;
    Ok(SAMPLE_BYTES as f64 / elapsed.as_secs_f64().max(0.001))
}

/// Dados que um disco com compressão não consegue encolher.
fn noise(length: usize) -> Vec<u8> {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .collect()
}

/// Quanto uma cópia completa deve levar em um destino com `speed` bytes por
/// segundo.
pub fn estimate(size: Size, speed: f64) -> Duration {
    let transfer = Duration::try_from_secs_f64(size.bytes as f64 / speed.max(1.));
    let files = u32::try_from(size.files).unwrap_or(u32::MAX);
    transfer
        .unwrap_or(Duration::MAX)
        .saturating_add(PER_FILE.saturating_mul(files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_and_repeated_sources_count_once() {
        let dir = std::env::temp_dir().join(format!("wc-backups-scan-{}", std::process::id()));
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a"), "12345").unwrap();
        fs::write(dir.join("sub").join("b"), "123").unwrap();

        let sources = [dir.join("sub"), dir.clone(), dir.clone()];
        let size = scan(&sources, &AtomicBool::new(false)).unwrap();
        assert_eq!((size.bytes, size.files, size.unreadable), (8, 2, 0));
        assert_eq!(scan(&sources, &AtomicBool::new(true)), None);

        let missing = scan(&[dir.join("nada")], &AtomicBool::new(false)).unwrap();
        assert_eq!(missing.unreadable, 1);

        assert!(write_speed(&dir).unwrap() > 0.);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_estimate_adds_transfer_and_file_costs() {
        let size = Size {
            bytes: 200,
            files: 500,
            unreadable: 0,
        };
        assert_eq!(estimate(size, 100.), Duration::from_secs(4));
    }
}
