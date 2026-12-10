//! Ícones embutidos no executável: nada é lido do disco em tempo de execução.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

macro_rules! icons {
    ($($variant:ident => $file:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum IconName {
            $($variant),+
        }

        impl IconName {
            pub const fn path(self) -> &'static str {
                match self {
                    $(Self::$variant => concat!("icons/", $file, ".svg")),+
                }
            }
        }

        const ICONS: &[(&str, &[u8])] = &[
            $((
                concat!("icons/", $file, ".svg"),
                include_bytes!(concat!("../assets/icons/", $file, ".svg")),
            )),+
        ];
    };
}

icons! {
    Backups => "backups",
    Bluetooth => "bluetooth",
    Cable => "cable",
    Camera => "camera",
    Caret => "caret",
    Check => "check",
    ChevronDown => "chevron-down",
    ChevronRight => "chevron-right",
    Close => "close",
    Controller => "controller",
    Copy => "copy",
    Dongle => "dongle",
    Download => "download",
    File => "file",
    Folder => "folder",
    Globe => "globe",
    Grip => "grip",
    Info => "info",
    Keyboard => "keyboard",
    Logo => "logo",
    Trash => "trash",
    Upload => "upload",
    Warning => "warning",
    Maximize => "maximize",
    Minimize => "minimize",
    Monitor => "monitor",
    Moon => "moon",
    Open => "open",
    PadBody => "pad-body",
    PadLine => "pad-line",
    Pencil => "pencil",
    Plus => "plus",
    Pointer => "pointer",
    Refresh => "refresh",
    Reset => "reset",
    Restore => "restore",
    Search => "search",
    Send => "send",
    Settings => "settings",
    Sun => "sun",
    Wrench => "wrench",
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_embedded() {
        for (name, _) in ICONS {
            let bytes = Assets.load(name).unwrap().unwrap();
            assert!(bytes.starts_with(b"<svg"), "{name}");
        }
    }
}
