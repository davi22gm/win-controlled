// Em release o app não abre uma janela de console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod autostart;
mod clock;
mod controllers;
mod cursor;
mod elevated;
mod gamebar;
mod hub;
mod input;
mod instance;
mod screenshot;
mod tray;
mod utilities;
mod windows_list;

use std::{process::ExitCode, rc::Rc, sync::Arc};

use wc_core::{
    Tray,
    backups::{self, Library},
    preferences::{self, PreferencesWriter},
};
use wc_ui::DesktopLink;

use crate::{
    autostart::{AUTOSTART_FLAG, WindowsAutostart},
    controllers::{DeviceWatch, WindowsControllers},
    instance::Instance,
    tray::SystemTray,
};

fn main() -> ExitCode {
    preferences::adopt_old_folder();
    let path = preferences::default_path();
    // O registro fica ao lado das preferências, e começa antes de tudo.
    match &path {
        Some(path) => wc_core::log::init(path.with_file_name(wc_core::log::FILE_NAME)),
        None => wc_core::log!("sem diretório de configuração; preferências não serão salvas"),
    }

    // Pedidos feitos de fora da janela, pela bandeja ou por uma nova cópia.
    let (requests, received) = async_channel::unbounded();
    // Antes de tudo: uma segunda cópia não deve tocar nas preferências. O lugar
    // fica ocupado até o app terminar.
    let _instance = match instance::claim(requests.clone()) {
        Ok(Instance::First(instance)) => Some(instance),
        Ok(Instance::Other) => {
            wc_core::log!("o app já está aberto; a janela dele foi chamada");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            wc_core::log!("não foi possível garantir uma única cópia: {error}");
            None
        }
    };

    let loaded = path
        .as_deref()
        .map(preferences::load_or_default)
        .unwrap_or_default();

    let backups = path
        .as_deref()
        .map(|path| Library::load(path.with_file_name(backups::FILE_NAME)))
        .unwrap_or_default();

    let writer = path.and_then(|path| {
        PreferencesWriter::spawn(path)
            .inspect_err(|error| wc_core::log!("preferências não serão salvas: {error}"))
            .ok()
    });

    // O ícone é mantido até a interface fechar e então removido da bandeja.
    let tray = SystemTray::spawn(requests)
        .inspect_err(|error| wc_core::log!("sem ícone na bandeja: {error}"))
        .ok();
    // Um só lugar no canal: os avisos de uma rajada viram uma releitura.
    let (changes, controller_changes) = async_channel::bounded(1);
    // Mantido até a interface fechar. Sem ele, resta o botão de atualizar.
    let _watch = DeviceWatch::start(changes)
        .inspect_err(|error| wc_core::log!("sem detecção de controles novos: {error}"))
        .ok();
    let (hub_events, hub_inputs) = async_channel::unbounded();
    if let Err(error) = hub::start(hub_events) {
        wc_core::log!("HUB indisponível: {error}");
    }
    let desktop = DesktopLink {
        backups,
        clock: clock::now,
        hub: Rc::new(hub::WindowsHub::new()),
        hub_inputs,
        windows: Arc::new(windows_list::WindowsList),
        screen: Arc::new(screenshot::WindowsScreen),
        utilities: Arc::new(utilities::WindowsUtilities),
        audio: Arc::new(audio::WindowsMixer::default()),
        controllers: Arc::new(WindowsControllers),
        controller_changes,
        autostarted: std::env::args().any(|argument| argument == AUTOSTART_FLAG),
        requests: received,
        tray: tray
            .as_ref()
            .map(|tray| Box::new(tray.handle()) as Box<dyn Tray>),
    };

    let exit = wc_ui::run(loaded, writer, desktop, Box::new(WindowsAutostart::new()));
    // Sair com o cursor do controle ligado não o deixa no Windows.
    cursor::restore();
    exit
}
