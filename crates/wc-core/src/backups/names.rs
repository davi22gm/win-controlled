//! O nome de cada item dentro de uma cópia. Dois itens de mesmo nome se
//! distinguem por um codinome (`sims-saves`); sem ele, são numerados.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use super::{Backup, copies::Rename};

/// O arquivo de cada cópia que diz de onde veio cada item.
pub const ORIGINS: &str = "origens.txt";
/// Entre o nome do item e o caminho original.
pub(super) const ARROW: &str = " ← ";

impl Backup {
    /// O codinome de `source`, se houver um preenchido.
    pub fn codename(&self, source: &Path) -> Option<&str> {
        self.codenames
            .get(source)
            .map(|codename| codename.trim())
            .filter(|codename| !codename.is_empty())
    }

    /// O nome pedido para cada item, ainda podendo repetir.
    fn wanted_names(&self) -> Vec<OsString> {
        self.sources
            .iter()
            .map(|source| match self.codename(source) {
                Some(codename) => {
                    let mut name = OsString::from(format!("{codename}-"));
                    name.push(base_name(source));
                    name
                }
                None => base_name(source),
            })
            .collect()
    }

    /// O nome de cada item na cópia, na ordem de `sources`. Os que repetem viram
    /// `saves` e `saves (2)`.
    pub fn item_names(&self) -> Vec<OsString> {
        let mut used = vec![ORIGINS.to_owned()];
        self.wanted_names()
            .into_iter()
            .map(|wanted| {
                let mut name = wanted.clone();
                let mut number = 2;
                while used.contains(&lower(&name)) {
                    name = wanted.clone();
                    name.push(format!(" ({number})"));
                    number += 1;
                }
                used.push(lower(&name));
                name
            })
            .collect()
    }

    /// Se outro item tem o mesmo nome de `source`, e por isso um codinome ajuda.
    pub fn shares_name(&self, source: &Path) -> bool {
        let name = lower(&base_name(source));
        self.sources
            .iter()
            .any(|other| other != source && lower(&base_name(other)) == name)
    }

    /// Se algum codinome leva um item a ter o nome de outro.
    pub(super) fn codenames_repeat(&self) -> bool {
        let names: Vec<String> = self.wanted_names().iter().map(lower).collect();
        self.sources.iter().enumerate().any(|(index, source)| {
            self.codename(source).is_some()
                && names
                    .iter()
                    .enumerate()
                    .any(|(other, name)| other != index && *name == names[index])
        })
    }

    /// Preenche o codinome dos itens de mesmo nome que ainda não têm um, com a
    /// pasta mais próxima que os diferencia.
    pub fn suggest_codenames(&mut self) {
        for source in self.sources.clone() {
            if self.codename(&source).is_some() || !self.shares_name(&source) {
                continue;
            }
            let name = lower(&base_name(&source));
            let rivals: Vec<&PathBuf> = self
                .sources
                .iter()
                .filter(|other| **other != source && lower(&base_name(other)) == name)
                .collect();
            let suggestion = distinct_part(&source, &rivals);
            let taken = |codename: &str| {
                self.sources.iter().any(|other| {
                    *other != source
                        && self
                            .codename(other)
                            .is_some_and(|used| used.to_lowercase() == codename.to_lowercase())
                })
            };
            let mut codename = suggestion.clone();
            let mut number = 2;
            while taken(&codename) {
                codename = format!("{suggestion}{number}");
                number += 1;
            }
            self.codenames.insert(source, codename);
        }
    }

    /// Apara os codinomes e descarta os vazios e os de itens que saíram.
    pub fn tidy_codenames(&mut self) {
        let sources = &self.sources;
        self.codenames.retain(|source, codename| {
            *codename = codename.trim().to_owned();
            !codename.is_empty() && sources.contains(source)
        });
    }

    /// O que muda de nome nas cópias antigas ao passar deste cadastro para `new`.
    /// Só entra o que se sabe de quem é: sem codinome, dois itens de mesmo nome
    /// podem ter sido numerados em qualquer ordem.
    pub fn renames_to(&self, new: &Backup) -> Vec<Rename> {
        let (old_names, new_names) = (self.item_names(), new.item_names());
        self.sources
            .iter()
            .zip(old_names)
            .filter(|(source, _)| self.codename(source).is_some() || !self.shares_name(source))
            .filter_map(|(source, from)| {
                let at = new.sources.iter().position(|other| other == source)?;
                let to = new_names[at].clone();
                (from != to).then_some(Rename { from, to })
            })
            .collect()
    }
}

/// O nome do arquivo ou pasta. A raiz de um disco não tem um.
fn base_name(source: &Path) -> OsString {
    source.file_name().map_or_else(
        || {
            let root = source.to_string_lossy().replace([':', '\\', '/'], "");
            OsString::from(format!("disco {root}"))
        },
        OsString::from,
    )
}

fn lower(name: &OsString) -> String {
    name.to_string_lossy().to_lowercase()
}

/// A pasta acima de `source` mais próxima cujo nome nenhum dos `rivals` tem na
/// mesma altura; sem nenhuma, a letra do disco.
fn distinct_part(source: &Path, rivals: &[&PathBuf]) -> String {
    let at = |path: &Path, level: usize| {
        path.ancestors()
            .nth(level)
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
    };
    let mut level = 1;
    while let Some(name) = at(source, level) {
        let lowered = name.to_lowercase();
        if rivals
            .iter()
            .all(|rival| at(rival, level).is_none_or(|other| other.to_lowercase() != lowered))
        {
            return name;
        }
        level += 1;
    }
    source
        .components()
        .next()
        .map(|root| {
            root.as_os_str()
                .to_string_lossy()
                .replace([':', '\\', '/', '?'], "")
        })
        .filter(|root| !root.is_empty())
        .unwrap_or_else(|| "2".to_owned())
}

/// O conteúdo de [`ORIGINS`].
pub(super) fn origins(backup: &Backup) -> String {
    backup
        .item_names()
        .iter()
        .zip(&backup.sources)
        .map(|(name, source)| format!("{}{ARROW}{}\n", name.to_string_lossy(), source.display()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(sources: &[&str]) -> Backup {
        Backup {
            sources: sources.iter().map(PathBuf::from).collect(),
            ..Backup::default()
        }
    }

    fn names(backup: &Backup) -> Vec<String> {
        backup
            .item_names()
            .iter()
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn items_with_the_same_name_get_a_codename_from_what_differs() {
        let mut backup = with(&[r"C:\Jogos\Sims\saves", r"C:\Jogos\Stardew\saves"]);
        assert_eq!(names(&backup), ["saves", "saves (2)"]);
        backup.suggest_codenames();
        assert_eq!(names(&backup), ["Sims-saves", "Stardew-saves"]);

        // A diferença pode estar mais acima, ou só no disco.
        let mut deep = with(&[r"C:\A\data\config.ini", r"C:\B\data\config.ini"]);
        deep.suggest_codenames();
        assert_eq!(names(&deep), ["A-config.ini", "B-config.ini"]);
        let mut disks = with(&[r"C:\x\saves", r"D:\x\saves"]);
        disks.suggest_codenames();
        assert_eq!(names(&disks), ["C-saves", "D-saves"]);

        // Sem nome repetido, nada é sugerido.
        let mut single = with(&[r"C:\Jogos\Sims\saves"]);
        single.suggest_codenames();
        assert!(single.codenames.is_empty());
    }

    #[test]
    fn only_codenames_make_a_repeated_name_a_problem() {
        let mut backup = with(&[r"C:\A\saves", r"C:\B\saves"]);
        assert!(!backup.codenames_repeat());
        for source in backup.sources.clone() {
            backup.codenames.insert(source, "jogo".into());
        }
        assert!(backup.codenames_repeat());
    }

    #[test]
    fn old_copies_are_renamed_only_when_the_owner_is_known() {
        let old = with(&[r"C:\Sims\saves"]);
        let mut new = with(&[r"C:\Sims\saves", r"C:\Stardew\saves"]);
        new.suggest_codenames();
        let rename = |from: &str, to: &str| Rename {
            from: from.into(),
            to: to.into(),
        };
        assert_eq!(old.renames_to(&new), [rename("saves", "Sims-saves")]);

        // Trocar o codinome renomeia de novo.
        let mut other = new.clone();
        other
            .codenames
            .insert(r"C:\Sims\saves".into(), "ts4".into());
        assert_eq!(new.renames_to(&other), [rename("Sims-saves", "ts4-saves")]);

        // Dois numerados não se sabe quem é quem.
        let numbered = with(&[r"C:\Sims\saves", r"C:\Stardew\saves"]);
        assert!(numbered.renames_to(&new).is_empty());
    }
}
