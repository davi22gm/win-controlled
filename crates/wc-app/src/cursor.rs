//! O cursor do controle. Enquanto ligado, a seta do Windows dá lugar ao desenho
//! do app, movido pelo próprio sistema (sem janela correndo atrás dele), e uma
//! thread própria o anda conforme o analógico direito.

#![allow(unsafe_code)] // Só há APIs do Win32 para isso.

use std::{
    io,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    thread::{self, Thread},
    time::{Duration, Instant},
};

use wc_core::pointer::{Motion, image};
use windows::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
        DeleteObject,
    },
    Media::{timeBeginPeriod, timeEndPeriod},
    System::Console::SetConsoleCtrlHandler,
    UI::{
        HiDpi::GetDpiForSystem,
        WindowsAndMessaging::{
            CreateIconIndirect, GetCursorPos, HCURSOR, ICONINFO, OCR_HAND, OCR_NORMAL,
            SPI_SETCURSORS, SYSTEM_CURSOR_ID, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCursorPos,
            SetSystemCursor, SystemParametersInfoW,
        },
    },
};

/// Lado do cursor em escala 100%.
const SIZE: f32 = 40.;
/// Intervalo do movimento: acima da taxa de qualquer monitor comum.
const STEP: Duration = Duration::from_millis(4);

static ON: AtomicBool = AtomicBool::new(false);
static STICK_X: AtomicU32 = AtomicU32::new(0);
static STICK_Y: AtomicU32 = AtomicU32::new(0);

/// A posição do analógico direito, vinda da leitura dos controles.
pub fn set_stick(x: f32, y: f32) {
    STICK_X.store(x.to_bits(), Ordering::Relaxed);
    STICK_Y.store(y.to_bits(), Ordering::Relaxed);
}

/// Cria a thread do movimento, parada até o cursor ser ligado.
pub fn start() -> io::Result<Thread> {
    // Um app que terminou sem desfazer não deixa o desenho para trás.
    restore();
    // SAFETY: a função registrada vale enquanto o processo existir.
    if let Err(error) = unsafe { SetConsoleCtrlHandler(Some(on_console_close), true) } {
        wc_core::log!("sem aviso de encerramento pelo terminal: {error}");
    }
    let mover = thread::Builder::new()
        .name("hub-cursor".into())
        .spawn(run)?;
    Ok(mover.thread().clone())
}

/// `Ctrl+C` no terminal encerra sem passar pelo fim do app.
unsafe extern "system" fn on_console_close(_: u32) -> windows::core::BOOL {
    if ON.load(Ordering::Relaxed) {
        restore();
    }
    // Segue o encerramento normal.
    false.into()
}

/// Liga ou desliga o desenho e o movimento.
pub fn show(visible: bool, mover: &Thread) {
    if ON.swap(visible, Ordering::Relaxed) == visible {
        return;
    }
    if visible {
        for (cursor, light) in [(OCR_NORMAL, false), (OCR_HAND, true)] {
            if let Err(error) = replace(cursor, light) {
                wc_core::log!("não foi possível desenhar o cursor: {error}");
            }
        }
        mover.unpark();
    } else {
        restore();
    }
}

/// Devolve os cursores escolhidos pelo usuário no Windows.
pub fn restore() {
    // SAFETY: sem ponteiros; só recarrega o esquema de cursores.
    let restored = unsafe {
        SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if let Err(error) = restored {
        wc_core::log!("não foi possível restaurar o cursor do Windows: {error}");
    }
}

fn scale() -> f32 {
    // SAFETY: sem argumentos.
    unsafe { GetDpiForSystem() }.max(96) as f32 / 96.
}

fn replace(cursor: SYSTEM_CURSOR_ID, light: bool) -> windows::core::Result<()> {
    let size = (SIZE * scale()).round() as u32;
    let (pixels, tip) = image(size, light);
    let header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            // Negativa: as linhas vêm de cima para baixo.
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: a seção tem `size * size` pixels de 4 bytes, o tamanho de `pixels`;
    // os mapas de bits são copiados pelo cursor e apagados em seguida.
    unsafe {
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &header, DIB_RGB_COLORS, &mut bits, None, 0)?;
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len());
        // A transparência vem das cores; a máscara só precisa existir.
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, None);
        let info = ICONINFO {
            fIcon: false.into(),
            xHotspot: tip.0,
            yHotspot: tip.1,
            hbmMask: mask,
            hbmColor: color,
        };
        let created = CreateIconIndirect(&info);
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        // O Windows passa a ser o dono do cursor.
        SetSystemCursor(HCURSOR(created?.0), cursor)
    }
}

fn run() {
    loop {
        while !ON.load(Ordering::Relaxed) {
            thread::park();
        }
        // Sem isto, uma espera de 4 ms dura cerca de 16.
        // SAFETY: desfeito com o mesmo valor ao desligar.
        unsafe { timeBeginPeriod(1) };
        let mut motion = Motion::default();
        let mut last = Instant::now();
        let scale = scale();
        while ON.load(Ordering::Relaxed) {
            thread::sleep(STEP);
            let now = Instant::now();
            // Um engasgo não vira um salto.
            let elapsed = now.duration_since(last).as_secs_f32().min(0.05);
            last = now;
            let x = f32::from_bits(STICK_X.load(Ordering::Relaxed));
            let y = f32::from_bits(STICK_Y.load(Ordering::Relaxed));
            let (dx, dy) = motion.step(x, y, elapsed, scale);
            if (dx, dy) == (0, 0) {
                continue;
            }
            let mut point = POINT::default();
            // SAFETY: o ponteiro vale durante a chamada. Uma falha, como na tela
            // de bloqueio, só deixa o cursor parado.
            unsafe {
                if GetCursorPos(&mut point).is_ok() {
                    let _ = SetCursorPos(point.x + dx, point.y + dy);
                }
            }
        }
        // SAFETY: par do `timeBeginPeriod`.
        unsafe { timeEndPeriod(1) };
    }
}
