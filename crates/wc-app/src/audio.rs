//! Os volumes do Windows: o da saída padrão e o de cada sessão de áudio, como no
//! Mixer de Volume. E o ícone de cada programa.

#![allow(unsafe_code)] // Só há APIs do Win32 para isso.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Mutex, PoisonError},
};

use wc_core::{
    mixer::{AudioMixer, Channel},
    windows::Thumbnail,
};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, SelectObject,
        },
        Media::Audio::{
            AudioSessionStateActive, Endpoints::IAudioEndpointVolume, IAudioSessionControl2,
            IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume,
            MMDeviceEnumerator, eConsole, eRender,
        },
        Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES,
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
        UI::{
            Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW},
            WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx},
        },
    },
    core::{Interface as _, PCWSTR, PWSTR, Result},
};

/// Lado do ícone, em pixels.
const ICON: i32 = 32;

#[derive(Default)]
pub struct WindowsMixer {
    /// O caminho de cada programa visto, pelo nome, para achar o ícone.
    paths: Mutex<HashMap<String, String>>,
}

fn device() -> Result<IMMDevice> {
    // SAFETY: inicializar o COM de novo na mesma thread só soma uma referência,
    // e um modo diferente já em uso também serve.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(eRender, eConsole)
    }
}

fn endpoint() -> Result<IAudioEndpointVolume> {
    // SAFETY: o dispositivo é válido.
    unsafe { device()?.Activate(CLSCTX_ALL, None) }
}

fn program(process: u32) -> Option<String> {
    // SAFETY: o identificador é fechado logo depois; o tamanho é o do buffer.
    unsafe {
        let opened = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut path = [0; 520];
        let mut length = path.len() as u32;
        let asked = QueryFullProcessImageNameW(
            opened,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(opened);
        asked.ok()?;
        Some(String::from_utf16_lossy(&path[..length as usize]))
    }
}

/// Uma sessão de áudio de um programa.
struct Session {
    path: String,
    name: String,
    volume: ISimpleAudioVolume,
    playing: bool,
}

fn sessions() -> Result<Vec<Session>> {
    // SAFETY: interfaces COM válidas, usadas na thread que as criou.
    unsafe {
        let manager: IAudioSessionManager2 = device()?.Activate(CLSCTX_ALL, None)?;
        let all = manager.GetSessionEnumerator()?;
        let mut found = Vec::new();
        for index in 0..all.GetCount()? {
            let control: IAudioSessionControl2 = all.GetSession(index)?.cast()?;
            // Os sons do sistema não têm programa (processo zero).
            let Some(path) = control
                .GetProcessId()
                .ok()
                .filter(|&process| process != 0)
                .and_then(program)
            else {
                continue;
            };
            let name = Path::new(&path)
                .file_stem()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            found.push(Session {
                playing: control.GetState()? == AudioSessionStateActive,
                volume: control.cast()?,
                name,
                path,
            });
        }
        Ok(found)
    }
}

fn percent(volume: f32) -> u8 {
    (volume.clamp(0., 1.) * 100.).round() as u8
}

impl AudioMixer for WindowsMixer {
    fn list(&self) -> Vec<Channel> {
        let mut channels = Vec::new();
        // SAFETY: interface válida.
        let master = endpoint().and_then(|endpoint| unsafe {
            Ok(Channel {
                volume: percent(endpoint.GetMasterVolumeLevelScalar()?),
                muted: endpoint.GetMute()?.as_bool(),
                ..Channel::default()
            })
        });
        match master {
            Ok(master) => channels.push(master),
            Err(error) => {
                wc_core::log!("sem saída de áudio: {error}");
                return channels;
            }
        }
        let sessions = sessions().unwrap_or_else(|error| {
            wc_core::log!("não foi possível ler os volumes dos programas: {error}");
            Vec::new()
        });
        let mut paths = self.paths.lock().unwrap_or_else(PoisonError::into_inner);
        for session in sessions {
            paths.insert(session.name.clone(), session.path);
            // Um programa pode ter várias sessões; vale uma entrada.
            if let Some(known) = channels.iter_mut().find(|known| known.key == session.name) {
                known.playing |= session.playing;
                continue;
            }
            // SAFETY: interface válida.
            let (volume, muted) = unsafe {
                (
                    session.volume.GetMasterVolume().map_or(0, percent),
                    session.volume.GetMute().is_ok_and(|muted| muted.as_bool()),
                )
            };
            channels.push(Channel {
                key: session.name.clone(),
                name: session.name,
                volume,
                muted,
                playing: session.playing,
            });
        }
        channels
    }

    fn set_volume(&self, key: &str, volume: u8) {
        let level = f32::from(volume.min(100)) / 100.;
        // SAFETY: interfaces válidas; o contexto de evento é opcional.
        let result = if key.is_empty() {
            endpoint().and_then(|endpoint| unsafe {
                endpoint.SetMute(false, std::ptr::null())?;
                endpoint.SetMasterVolumeLevelScalar(level, std::ptr::null())
            })
        } else {
            sessions().and_then(|sessions| {
                for session in sessions.iter().filter(|session| session.name == key) {
                    // SAFETY: como acima.
                    unsafe {
                        session.volume.SetMute(false, std::ptr::null())?;
                        session.volume.SetMasterVolume(level, std::ptr::null())?;
                    }
                }
                Ok(())
            })
        };
        if let Err(error) = result {
            wc_core::log!("não foi possível mudar o volume: {error}");
        }
    }

    fn icon(&self, key: &str) -> Option<Thumbnail> {
        let path = self
            .paths
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .cloned()?;
        let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: ICON,
                biHeight: -ICON,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: o caminho termina em zero; o ícone e os objetos de desenho são
        // destruídos antes de sair, e a seção tem o tamanho lido.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let mut info = SHFILEINFOW::default();
            let found = SHGetFileInfoW(
                PCWSTR(path.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut info),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            );
            if found == 0 || info.hIcon.is_invalid() {
                return None;
            }
            let memory = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let pixels = CreateDIBSection(None, &header, DIB_RGB_COLORS, &mut bits, None, 0)
                .ok()
                .and_then(|bitmap| {
                    let previous = SelectObject(memory, bitmap.into());
                    let drawn =
                        DrawIconEx(memory, 0, 0, info.hIcon, ICON, ICON, 0, None, DI_NORMAL);
                    let pixels = drawn.is_ok().then(|| {
                        std::slice::from_raw_parts(bits.cast::<u8>(), (ICON * ICON * 4) as usize)
                            .to_vec()
                    });
                    SelectObject(memory, previous);
                    let _ = DeleteObject(bitmap.into());
                    pixels
                });
            let _ = DeleteDC(memory);
            let _ = DestroyIcon(info.hIcon);
            pixels.map(|pixels| Thumbnail {
                width: ICON as u32,
                height: ICON as u32,
                pixels,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_lists_the_volumes_without_changing_them() {
        let mixer = WindowsMixer::default();
        // Visível com `-- --nocapture`. Sem saída de áudio, a lista é vazia.
        for channel in mixer.list() {
            let icon = (!channel.key.is_empty()).then(|| mixer.icon(&channel.key).is_some());
            println!(
                "[{}] {}%, tocando {}, ícone {icon:?}",
                channel.name, channel.volume, channel.playing
            );
            assert!(channel.volume <= 100);
        }
    }
}
