//! Atalhos (`.lnk`) e pastas especiais do Windows.

// Chamadas COM do shell. Os objetos têm dono e são liberados ao sair do escopo.
#![allow(unsafe_code)]

use std::{
    io,
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize, IPersistFile,
        },
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT,
            SHGetKnownFolderPath, ShellLink,
        },
    },
    core::{GUID, HSTRING, Interface as _},
};

/// A pasta de programas do menu Iniciar do usuário.
pub fn start_menu_dir() -> io::Result<PathBuf> {
    known_folder(&FOLDERID_Programs)
}

/// A área de trabalho do usuário (acompanha o OneDrive, se redirecionada).
pub fn desktop_dir() -> io::Result<PathBuf> {
    known_folder(&FOLDERID_Desktop)
}

fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    // SAFETY: `id` é válido; a memória devolvida é liberada logo após a cópia.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(to_io)?;
        let result = path.to_string().map(PathBuf::from).map_err(to_io);
        CoTaskMemFree(Some(path.0.cast()));
        result
    }
}

/// Cria (ou substitui) um atalho para `target`, com o ícone do próprio programa.
pub fn create(link: &Path, target: &Path, description: &str) -> io::Result<()> {
    // SAFETY: COM é iniciado e encerrado nesta mesma thread, e os objetos
    // vivem só dentro de `save`.
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = save(link, target, description);
        if initialized {
            CoUninitialize();
        }
        result
    }
}

unsafe fn save(link: &Path, target: &Path, description: &str) -> io::Result<()> {
    // SAFETY: ver `create`.
    unsafe {
        let shell_link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(to_io)?;
        shell_link
            .SetPath(&HSTRING::from(target.as_os_str()))
            .map_err(to_io)?;
        if let Some(dir) = target.parent() {
            shell_link
                .SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))
                .map_err(to_io)?;
        }
        shell_link
            .SetDescription(&HSTRING::from(description))
            .map_err(to_io)?;
        shell_link
            .SetIconLocation(&HSTRING::from(target.as_os_str()), 0)
            .map_err(to_io)?;
        let file: IPersistFile = shell_link.cast().map_err(to_io)?;
        file.Save(&HSTRING::from(link.as_os_str()), true)
            .map_err(to_io)
    }
}

fn to_io(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}
