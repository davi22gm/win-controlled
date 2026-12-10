//! Interface do WinControlled.
//!
//! A única entrada pública é [`run`], que abre a janela principal e bloqueia até
//! o app ser encerrado.

mod actions;
mod assets;
mod components;
mod files;
mod hub;
mod i18n;
pub mod kit;
mod pages;
mod settings;
mod shell;
mod theme;

use std::{
    process::ExitCode,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use async_channel::Receiver;
use gpui::{
    App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, px, size,
};
use wc_core::{
    AppRequest, Autostart, Controllers, Preferences, Tray, WindowPlacement,
    backups::{Backup, Library, clock::Clock},
    hub::{HubInput, HubSystem},
    mixer::AudioMixer,
    preferences::PreferencesWriter,
    screenshot::ScreenCapture,
    utilities::Utilities,
    windows::Windows,
};

use crate::{assets::Assets, settings::Settings, shell::Shell};

pub const APP_NAME: &str = "WinControlled";

/// Ligação da interface com a área de trabalho do sistema.
pub struct DesktopLink {
    /// O que o HUB pede ao sistema.
    pub hub: Rc<dyn HubSystem>,
    /// Os controles e o teclado, para os atalhos do HUB.
    pub hub_inputs: Receiver<HubInput>,
    /// As janelas abertas, para a grade do HUB.
    pub windows: Arc<dyn Windows>,
    /// A captura de tela, para os prints.
    pub screen: Arc<dyn ScreenCapture>,
    /// A manutenção do Windows, para a página Utilidades.
    pub utilities: Arc<dyn Utilities>,
    /// Os backups cadastrados e onde gravá-los.
    pub backups: (Library, Vec<Backup>),
    /// A hora local, para o intervalo e o nome das cópias.
    pub clock: Clock,
    /// Os volumes, para o mixer do HUB.
    pub audio: Arc<dyn AudioMixer>,
    /// Lê os controles ligados ao computador.
    pub controllers: Arc<dyn Controllers>,
    /// Avisa que um dispositivo entrou ou saiu.
    pub controller_changes: Receiver<()>,
    /// O que o usuário pede de fora da janela.
    pub requests: Receiver<AppRequest>,
    /// O ícone na bandeja; `None` se não pôde ser criado.
    pub tray: Option<Box<dyn Tray>>,
    /// O Windows abriu o app ao entrar, e não o usuário.
    pub autostarted: bool,
}

/// Abre o app com as preferências carregadas. Sem `writer`, alterações valem
/// apenas para a sessão atual. Sem ícone na bandeja, fechar a janela encerra o
/// app.
pub fn run(
    preferences: Preferences,
    writer: Option<PreferencesWriter>,
    desktop: DesktopLink,
    autostart: Box<dyn Autostart>,
) -> ExitCode {
    let minimized = desktop.autostarted && preferences.start_minimized;
    let failed = Arc::new(AtomicBool::new(false));
    let failed_in_app = Arc::clone(&failed);

    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            Settings::init(preferences, writer, cx);
            actions::bind_keys(cx);
            hub::Hub::init(
                Rc::clone(&desktop.hub),
                Arc::clone(&desktop.windows),
                Arc::clone(&desktop.screen),
                Arc::clone(&desktop.audio),
                desktop.hub_inputs.clone(),
                cx,
            );

            if let Err(error) = open_main_window(desktop, autostart, minimized, cx) {
                wc_core::log!("não foi possível abrir a janela: {error}");
                failed_in_app.store(true, Ordering::Relaxed);
                cx.quit();
                return;
            }
            cx.activate(true);
        });

    if failed.load(Ordering::Relaxed) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn open_main_window(
    desktop: DesktopLink,
    autostart: Box<dyn Autostart>,
    minimized: bool,
    cx: &mut App,
) -> Result<(), Box<dyn std::error::Error>> {
    let options = WindowOptions {
        window_bounds: Some(initial_bounds(cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            // A barra de título é desenhada pelo app.
            appears_transparent: true,
            ..Default::default()
        }),
        window_min_size: Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))),
        app_id: Some("WinControlled".into()),
        ..Default::default()
    };

    let window = cx.open_window(options, |window, cx| {
        cx.new(|cx| Shell::new(desktop, autostart, window, cx))
    })?;
    if minimized {
        // Como se o usuário a tivesse minimizado: a bandeja a esconde, se for essa
        // a preferência.
        window.update(cx, |_, window, _| window.minimize_window())?;
    }
    Ok(())
}

const DEFAULT_SIZE: (f32, f32) = (1200., 750.);
const MIN_SIZE: (f32, f32) = (860., 540.);
/// Abaixo disso o tamanho informado não é de uma janela de verdade.
const SANE_SIZE: u32 = 200;

/// Onde a janela abre: onde estava da última vez, se ainda couber em alguma
/// tela, ou centralizada.
fn initial_bounds(cx: &App) -> WindowBounds {
    let centered = || {
        WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1)),
            cx,
        ))
    };
    // Valores minúsculos vêm de uma janela que não estava na tela.
    let Some(saved) = Settings::preferences(cx)
        .window
        .filter(|saved| saved.width >= SANE_SIZE && saved.height >= SANE_SIZE)
    else {
        return centered();
    };

    let bounds = Bounds::new(
        point(px(saved.x as f32), px(saved.y as f32)),
        size(
            px((saved.width as f32).max(MIN_SIZE.0)),
            px((saved.height as f32).max(MIN_SIZE.1)),
        ),
    );
    // A tela pode ter sido desconectada ou mudado de resolução.
    let on_screen = cx
        .displays()
        .iter()
        .any(|display| display.bounds().contains(&bounds.center()));
    if !on_screen {
        return centered();
    }
    if saved.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    }
}

/// O que guardar sobre a janela; `None` quando ela está minimizada, em tela
/// cheia ou informa um tamanho que não é real.
///
/// Maximizada, vale a posição de restauração. Fora disso, vale a posição real,
/// que acompanha também os layouts do Windows e do PowerToys (metade, quarto da
/// tela etc.), cuja posição "normal" o sistema informa em outras coordenadas.
fn placement(window: &gpui::Window) -> Option<WindowPlacement> {
    let maximized = window.is_maximized();
    let bounds = if maximized {
        let (WindowBounds::Maximized(bounds) | WindowBounds::Windowed(bounds)) =
            window.window_bounds()
        else {
            return None;
        };
        bounds
    } else if matches!(window.window_bounds(), WindowBounds::Fullscreen(_)) {
        return None;
    } else {
        window.bounds()
    };

    let (x, y) = (bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
    let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
    // Minimizada, a janela vai para muito longe da tela.
    if x < -10_000. || y < -10_000. || width < SANE_SIZE as f32 || height < SANE_SIZE as f32 {
        return None;
    }
    Some(WindowPlacement {
        x: x.round() as i32,
        y: y.round() as i32,
        width: width.round() as u32,
        height: height.round() as u32,
        maximized,
    })
}
