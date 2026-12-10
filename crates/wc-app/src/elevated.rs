//! Roda programas do Windows como administrador, com a janela escondida.

#![allow(unsafe_code)] // Só há APIs do Win32 para isso.

use std::{io, thread};

use windows::{
    Win32::{
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            SystemInformation::GetSystemDirectoryW,
            Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        },
        UI::{
            Shell::{
                SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
            },
            WindowsAndMessaging::SW_HIDE,
        },
    },
    core::{PCWSTR, w},
};

use crate::controllers::Handle;

/// Roda `program`, um executável da pasta do sistema, como administrador e
/// devolve o código de saída. O shell exige COM na thread, então uma própria faz
/// o serviço e a de quem chama não é tocada.
pub fn run(program: &'static str, arguments: &str) -> io::Result<u32> {
    let arguments = arguments.to_owned();
    thread::spawn(move || run_here(program, &arguments))
        .join()
        .map_err(|_| io::Error::other("a thread do comando terminou com erro"))?
}

fn run_here(program: &str, arguments: &str) -> io::Result<u32> {
    let mut directory = [0u16; 260];
    // SAFETY: o tamanho do buffer vai junto com a fatia.
    let length = unsafe { GetSystemDirectoryW(Some(&mut directory)) } as usize;
    if length == 0 || length >= directory.len() {
        return Err(io::Error::last_os_error());
    }
    // Caminho completo: nenhum outro programa com o mesmo nome ganha a permissão.
    let program = wide(&format!(
        "{}\\{program}",
        String::from_utf16_lossy(&directory[..length])
    ));
    let arguments = wide(arguments);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: os textos terminam em zero e vivem até o fim da função.
    unsafe {
        // Já inicializado em outro modo também serve.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // Falha também quando o usuário recusa a permissão.
        ShellExecuteExW(&mut info).map_err(io::Error::other)?;
    }
    let process = Handle(info.hProcess);
    let mut code = 0;
    // SAFETY: `process` é o identificador devolvido acima, ainda aberto.
    unsafe {
        WaitForSingleObject(process.0, INFINITE);
        GetExitCodeProcess(process.0, &mut code).map_err(io::Error::other)?;
    }
    Ok(code)
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
