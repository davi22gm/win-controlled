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
    /// Segundos a somar à hora universal para ter a local.
    fn utc_offset(&self) -> i64;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shot {
    pub path: PathBuf,
    pub modified: SystemTime,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Period {
    #[default]
    All,
    Today,
    Yesterday,
    /// De domingo até hoje.
    Week,
    Month,
}

impl Period {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Today,
        Self::Yesterday,
        Self::Week,
        Self::Month,
    ];

    /// Se um print de `moment` está no período, visto de `now`.
    pub fn holds(self, moment: SystemTime, now: SystemTime, offset: i64) -> bool {
        let (day, today) = (local_day(moment, offset), local_day(now, offset));
        match self {
            Self::All => true,
            Self::Today => day == today,
            Self::Yesterday => day == today - 1,
            // O dia zero foi uma quinta-feira.
            Self::Week => day <= today && day >= today - (today + 4).rem_euclid(7),
            Self::Month => day <= today && day > today - i64::from(day_of_month(today)),
        }
    }
}

/// Dias desde 1º de janeiro de 1970, na hora local.
fn local_day(moment: SystemTime, offset: i64) -> i64 {
    let seconds = moment
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    (seconds + offset).div_euclid(86_400)
}

/// O dia do mês de um dia contado desde 1970 (calendário gregoriano).
fn day_of_month(day: i64) -> u32 {
    let shifted = day + 719_468;
    let era = shifted.div_euclid(146_097);
    let in_era = shifted - era * 146_097;
    let year = (in_era - in_era / 1460 + in_era / 36_524 - in_era / 146_096) / 365;
    let in_year = in_era - (365 * year + year / 4 - year / 100);
    // Meses contados a partir de março.
    let month = (5 * in_year + 2) / 153;
    (in_year - (153 * month + 2) / 5 + 1) as u32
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
pub fn list(folder: &Path) -> io::Result<Vec<Shot>> {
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
    Ok(found
        .into_iter()
        .map(|(modified, path)| Shot { path, modified })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_follow_the_local_calendar() {
        let day = |number: i64, hour: i64| {
            SystemTime::UNIX_EPOCH
                + std::time::Duration::from_secs((number * 86_400 + hour * 3600) as u64)
        };
        // 2026-12-09, uma quarta-feira, é o dia 20796.
        let (now, offset) = (day(20_796, 15), -3 * 3600);
        assert_eq!(day_of_month(20_796), 9);
        let holds = |period: Period, number, hour| period.holds(day(number, hour), now, offset);
        assert!(holds(Period::Today, 20_796, 4));
        // De madrugada em hora universal ainda é a véspera aqui.
        assert!(holds(Period::Yesterday, 20_796, 1));
        assert!(holds(Period::Week, 20_793, 12));
        assert!(!holds(Period::Week, 20_792, 12));
        assert!(holds(Period::Month, 20_788, 12));
        assert!(!holds(Period::Month, 20_787, 12));
        assert!(holds(Period::All, 0, 0));
    }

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
        let found: Vec<PathBuf> = list(&folder)
            .unwrap()
            .into_iter()
            .map(|shot| shot.path)
            .collect();
        assert_eq!(found, [first]);
        fs::remove_dir_all(folder).unwrap();
    }
}
