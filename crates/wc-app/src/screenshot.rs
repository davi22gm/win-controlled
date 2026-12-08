//! A captura de um monitor em PNG.

#![allow(unsafe_code)] // Só há APIs do Win32 para isso.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use image::{ExtendedColorType, ImageEncoder as _, codecs::png::PngEncoder};
use wc_core::{
    hub::Screen,
    screenshot::{ScreenCapture, free_path},
};
use windows::Win32::{
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC,
        CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SRCCOPY,
        SelectObject,
    },
    System::{
        Com::CoTaskMemFree,
        SystemInformation::GetLocalTime,
        Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION},
    },
    UI::Shell::{FOLDERID_Pictures, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
};

pub struct WindowsScreen;

/// Os pixels do retângulo, em BGRA de cima para baixo.
fn grab(area: Screen) -> io::Result<Vec<u8>> {
    let header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: area.width,
            // Negativa: as linhas vêm de cima para baixo.
            biHeight: -area.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let length = usize::try_from(area.width.max(0) as i64 * area.height.max(0) as i64 * 4)
        .map_err(io::Error::other)?;
    // SAFETY: a seção tem `length` bytes, e os objetos criados são apagados
    // antes de sair.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let mut bits = std::ptr::null_mut();
        let result = CreateDIBSection(None, &header, DIB_RGB_COLORS, &mut bits, None, 0).and_then(
            |bitmap| {
                let previous = SelectObject(memory, bitmap.into());
                let copied = BitBlt(
                    memory,
                    0,
                    0,
                    area.width,
                    area.height,
                    Some(screen),
                    area.x,
                    area.y,
                    // Inclui as janelas transparentes por cima.
                    SRCCOPY | CAPTUREBLT,
                );
                let pixels =
                    copied.map(|()| std::slice::from_raw_parts(bits.cast::<u8>(), length).to_vec());
                SelectObject(memory, previous);
                let _ = DeleteObject(bitmap.into());
                pixels
            },
        );
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        result.map_err(io::Error::other)
    }
}

/// Grava os pixels BGRA como um PNG opaco.
fn save(path: &Path, mut pixels: Vec<u8>, width: u32, height: u32) -> io::Result<()> {
    for pixel in pixels.chunks_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(&pixels, width, height, ExtendedColorType::Rgba8)
        .map_err(io::Error::other)?;
    fs::write(path, png)
}

impl ScreenCapture for WindowsScreen {
    fn utc_offset(&self) -> i64 {
        let mut zone = TIME_ZONE_INFORMATION::default();
        // SAFETY: o ponteiro vale durante a chamada.
        let kind = unsafe { GetTimeZoneInformation(&mut zone) };
        // 2 indica o horário de verão em vigor.
        let extra = if kind == 2 {
            zone.DaylightBias
        } else {
            zone.StandardBias
        };
        -i64::from(zone.Bias + extra) * 60
    }

    fn default_folder(&self) -> Option<PathBuf> {
        // SAFETY: o texto devolvido é lido e liberado em seguida.
        let pictures = unsafe {
            let found = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None)
                .inspect_err(|error| wc_core::log!("pasta Imagens indisponível: {error}"))
                .ok()?;
            let path = found.to_string().ok();
            CoTaskMemFree(Some(found.0.cast()));
            path?
        };
        Some(PathBuf::from(pictures).join("Win-Controlled"))
    }

    fn capture(&self, area: Screen, folder: &Path) -> io::Result<PathBuf> {
        let pixels = grab(area)?;
        fs::create_dir_all(folder)?;
        // SAFETY: sem argumentos.
        let now = unsafe { GetLocalTime() };
        let moment = format!(
            "{:04}-{:02}-{:02} {:02}-{:02}-{:02}",
            now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
        );
        let path = free_path(folder, &moment);
        save(&path, pixels, area.width as u32, area.height as u32)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pixels_become_a_png_with_the_colors_in_order() {
        let path = std::env::temp_dir().join(format!("wc-png-{}.png", std::process::id()));
        // Um pixel azul, em BGRA.
        save(&path, vec![255, 0, 0, 0], 1, 1).unwrap();
        let read = image::open(&path).unwrap().to_rgba8();
        assert_eq!(read.get_pixel(0, 0).0, [0, 0, 255, 255]);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn windows_informs_the_pictures_folder() {
        assert!(
            WindowsScreen
                .default_folder()
                .is_some_and(|path| path.is_absolute())
        );
    }
}
