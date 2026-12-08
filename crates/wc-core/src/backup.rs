//! Os arquivos exportados: os perfis de um controle ou todas as configurações.
//!
//! Cada um diz o que é na chave `win_controlled`, para um TOML qualquer não ser
//! aceito e trocar tudo por valores padrão.

use std::{fs, io, io::Read as _, path::Path};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    Preferences,
    profile::{ControllerProfiles, Profile},
};

const VERSION: u32 = 1;
/// Muito acima do que o app gera; recusa um arquivo escolhido por engano.
const MAX_SIZE: u64 = 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct ProfilesFile {
    win_controlled: String,
    version: u32,
    profiles: Vec<Profile>,
}

#[derive(Serialize, Deserialize)]
struct SettingsFile {
    win_controlled: String,
    version: u32,
    preferences: Preferences,
}

/// Lê um arquivo escolhido pelo usuário.
pub fn read(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    fs::File::open(path)?
        .take(MAX_SIZE + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > MAX_SIZE {
        return Err(io::Error::other("arquivo grande demais"));
    }
    Ok(text)
}

fn encode(file: &impl Serialize) -> io::Result<String> {
    toml::to_string_pretty(file).map_err(io::Error::other)
}

fn decode<T: DeserializeOwned>(text: &str, kind: &str) -> io::Result<T> {
    let table: toml::Table = toml::from_str(text).map_err(io::Error::other)?;
    let found = table.get("win_controlled").and_then(toml::Value::as_str);
    if found != Some(kind) {
        return Err(io::Error::other("o arquivo não é deste tipo"));
    }
    let version = table.get("version").and_then(toml::Value::as_integer);
    if version.is_none_or(|version| version > i64::from(VERSION)) {
        return Err(io::Error::other("o arquivo é de uma versão mais nova"));
    }
    toml::from_str(text).map_err(io::Error::other)
}

pub fn encode_profiles(profiles: &ControllerProfiles) -> io::Result<String> {
    encode(&ProfilesFile {
        win_controlled: "profiles".into(),
        version: VERSION,
        profiles: profiles.profiles.clone(),
    })
}

pub fn decode_profiles(text: &str) -> io::Result<Vec<Profile>> {
    let file: ProfilesFile = decode(text, "profiles")?;
    Ok(file.profiles)
}

pub fn encode_settings(preferences: &Preferences) -> io::Result<String> {
    encode(&SettingsFile {
        win_controlled: "settings".into(),
        version: VERSION,
        // O que foi digitado não vai no arquivo: pode haver algo sigiloso.
        preferences: Preferences {
            recents: Vec::new(),
            ..preferences.clone()
        },
    })
}

pub fn decode_settings(text: &str) -> io::Result<Preferences> {
    let file: SettingsFile = decode(text, "settings")?;
    Ok(file.preferences)
}

/// As preferências depois de importar `imported` sobre as atuais. A janela e a
/// página aberta são deste computador, e os controles silenciados se somam: sem
/// eles na lista não haveria como reativar.
pub fn merge_settings(current: &Preferences, imported: Preferences) -> Preferences {
    let mut silenced = current.silenced_controllers.clone();
    for controller in &imported.silenced_controllers {
        if !silenced.iter().any(|known| known.id == controller.id) {
            silenced.push(controller.clone());
        }
    }
    Preferences {
        window: current.window,
        recents: current.recents.clone(),
        last_page: current.last_page,
        silenced_controllers: silenced,
        controller_profiles: imported
            .controller_profiles
            .into_iter()
            .map(ControllerProfiles::fixed)
            .collect(),
        ..imported
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Connection, Controller, ThemePreference};

    #[test]
    fn each_file_comes_back_and_is_not_taken_for_the_other() {
        let mut profiles = ControllerProfiles::new("pad".into());
        profiles.create("FPS");
        let exported = encode_profiles(&profiles).unwrap();
        assert_eq!(decode_profiles(&exported).unwrap(), profiles.profiles);

        let preferences = Preferences {
            theme: ThemePreference::Dark,
            controller_profiles: vec![profiles],
            ..Preferences::default()
        };
        let settings = encode_settings(&preferences).unwrap();
        assert_eq!(decode_settings(&settings).unwrap(), preferences);
        let typed = Preferences {
            recents: vec![crate::recent::Recent {
                text: "segredo".into(),
                ..Default::default()
            }],
            ..preferences.clone()
        };
        assert!(!encode_settings(&typed).unwrap().contains("segredo"));

        assert!(decode_profiles(&settings).is_err());
        assert!(decode_settings(&exported).is_err());
        assert!(decode_settings("theme = \"dark\"").is_err());
        assert!(decode_settings(&settings.replace("version = 1", "version = 9")).is_err());
    }

    #[test]
    fn importing_never_forgets_a_silenced_controller() {
        let current = Preferences {
            silenced_controllers: vec![Controller {
                id: "a".into(),
                name: "A".into(),
                connection: Connection::Cable,
                vendor: 0,
                product: 0,
                revision: 0,
                silenced: false,
            }],
            ..Preferences::default()
        };
        let merged = merge_settings(&current, Preferences::default());
        assert_eq!(merged.silenced_controllers, current.silenced_controllers);
    }
}
