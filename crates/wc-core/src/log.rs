//! Registro de falhas em arquivo. Em release não há console, e sem ele os erros
//! se perderiam.

use std::{
    fmt,
    fs::{self, OpenOptions},
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

pub const FILE_NAME: &str = "win-controlled.log";
/// Ao passar disto, o registro vira `.log.old` e outro é começado.
const MAX_BYTES: u64 = 512 * 1024;

static PATH: OnceLock<PathBuf> = OnceLock::new();
/// Uma linha por vez, também durante a troca de arquivo.
static WRITING: Mutex<()> = Mutex::new(());

/// Registra uma falha, no console e no arquivo. Aceita o mesmo que `format!`.
#[macro_export]
macro_rules! log {
    ($($argument:tt)*) => {
        $crate::log::write(::std::format_args!($($argument)*))
    };
}

/// Passa a gravar em `path` e registra também os pânicos. Antes disso, só o
/// console recebe as mensagens.
pub fn init(path: PathBuf) {
    if PATH.set(path).is_err() {
        return;
    }
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        record(format_args!(
            "pânico na thread {}: {info}",
            thread.name().unwrap_or("sem nome")
        ));
        default(info);
    }));
}

pub fn write(message: fmt::Arguments<'_>) {
    // Sem console, a escrita falha e é ignorada.
    let _ = writeln!(io::stderr(), "win-controlled: {message}");
    record(message);
}

fn record(message: fmt::Arguments<'_>) {
    let Some(path) = PATH.get() else {
        return;
    };
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    if let Err(error) = append(path, &format!("{} {message}\n", timestamp(seconds))) {
        // Não há outro lugar onde registrar.
        let _ = writeln!(
            io::stderr(),
            "win-controlled: registro não gravado: {error}"
        );
    }
}

fn append(path: &Path, line: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::metadata(path).is_ok_and(|file| file.len() >= MAX_BYTES) {
        fs::rename(path, path.with_extension("log.old"))?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

/// Data e hora em UTC, a partir dos segundos desde 1970.
fn timestamp(seconds: u64) -> String {
    let (mut days, time) = (seconds / 86_400, seconds % 86_400);
    let leap = |year: u64| {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    };
    let mut year = 1970;
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let february = 28 + u64::from(leap(year));
    let mut month = 1;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    format!(
        "{year}-{month:02}-{:02} {:02}:{:02}:{:02}Z",
        days + 1,
        time / 3600,
        time / 60 % 60,
        time % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_is_written_as_a_utc_date() {
        assert_eq!(timestamp(0), "1970-01-01 00:00:00Z");
        // O dia 29 de um ano bissexto.
        assert_eq!(timestamp(1_709_210_096), "2024-02-29 12:34:56Z");
        assert_eq!(timestamp(1_735_689_599), "2024-12-31 23:59:59Z");
    }

    #[test]
    fn a_full_log_is_set_aside() {
        let dir = std::env::temp_dir().join(format!("win-controlled-log-{}", std::process::id()));
        let path = dir.join(FILE_NAME);
        append(&path, &"x".repeat(MAX_BYTES as usize)).unwrap();
        append(&path, "novo\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "novo\n");
        let old = fs::metadata(path.with_extension("log.old")).unwrap();
        assert_eq!(old.len(), MAX_BYTES);
        fs::remove_dir_all(dir).unwrap();
    }
}
