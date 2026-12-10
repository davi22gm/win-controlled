//! As utilidades de manutenção no Windows: áudio, rede e limpeza de cache.

#![allow(unsafe_code)] // Só há APIs do Win32 para isso.

use std::{io, path::PathBuf};

use wc_core::utilities::{self, CacheFolder, CacheKind, CleanReport, Roots, Utilities};
use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;

use crate::elevated;

pub struct WindowsUtilities;

/// Roda o `cmd.exe` do Windows como administrador.
fn elevate(arguments: &str) -> io::Result<u32> {
    elevated::run("cmd.exe", arguments)
}

/// A pasta do Windows vem da API, e não do ambiente: ela vai para comandos com
/// permissão de administrador.
fn roots() -> io::Result<Roots> {
    let mut buffer = [0u16; 260];
    // SAFETY: o tamanho do buffer vai junto com a fatia.
    let length = unsafe { GetSystemWindowsDirectoryW(Some(&mut buffer)) } as usize;
    if length == 0 || length >= buffer.len() {
        return Err(io::Error::last_os_error());
    }
    Ok(Roots {
        windows: PathBuf::from(String::from_utf16_lossy(&buffer[..length])),
        local_app_data: std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
        temp: std::env::temp_dir(),
    })
}

impl Utilities for WindowsUtilities {
    fn scan_cache(&self) -> Vec<CacheFolder> {
        roots().map_or_else(
            |error| {
                wc_core::log!("não foi possível achar a pasta do Windows: {error}");
                Vec::new()
            },
            |roots| utilities::scan(&roots),
        )
    }

    fn clean_cache(&self, kinds: &[CacheKind]) -> CleanReport {
        match roots() {
            Ok(roots) => utilities::clean(&roots, kinds, &elevate),
            Err(error) => {
                wc_core::log!("não foi possível achar a pasta do Windows: {error}");
                CleanReport::default()
            }
        }
    }

    fn reset_audio(&self) -> io::Result<()> {
        utilities::reset_audio(&elevate)
    }

    fn reset_network(&self) -> io::Result<()> {
        utilities::reset_network(&elevate)
    }
}
