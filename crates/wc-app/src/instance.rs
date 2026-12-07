//! Instância única: abrir o app de novo mostra a janela do que já está aberto.
//!
//! Um evento do Windows com nome fixo serve às duas coisas: quem o encontra já
//! criado sabe que há um app aberto e o sinaliza, pedindo a janela. O evento vale
//! para a sessão do usuário e deixa de existir quando o app termina, mesmo que
//! ele seja encerrado à força.

// Chamadas Win32 de sincronização. Os identificadores têm dono e vivem enquanto
// são usados.
#![allow(unsafe_code)]

use std::{
    io,
    os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle},
    sync::Arc,
    thread::{self, JoinHandle},
};

use async_channel::Sender;
use wc_core::AppRequest;
use windows::{
    Win32::{
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
        },
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects},
        UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
    },
    core::{HSTRING, PCWSTR},
};

/// `Local\` limita o nome à sessão do usuário.
const NAME: &str = r"Local\Win-Controlled.Open";

/// O resultado de [`claim`].
pub enum Instance {
    /// Não havia outro app aberto. Guarde o valor enquanto este rodar.
    First(FirstInstance),
    /// Já há um app aberto, que foi avisado para mostrar a janela.
    Other,
}

/// Atende aos pedidos das próximas cópias do app. Ao ser descartado, deixa de
/// ocupar o lugar.
pub struct FirstInstance {
    stop: Arc<OwnedHandle>,
    thread: Option<JoinHandle<()>>,
}

/// Descobre se este é o único app aberto. Se for, `requests` passa a receber os
/// pedidos de quem tentar abrir outro.
pub fn claim(requests: Sender<AppRequest>) -> io::Result<Instance> {
    claim_named(NAME, requests)
}

fn claim_named(name: &str, requests: Sender<AppRequest>) -> io::Result<Instance> {
    // Fica em uma variável para nada ser liberado entre a criação e a consulta
    // do último erro.
    let name = HSTRING::from(name);
    let (open, existed) = match create_event(PCWSTR(name.as_ptr())) {
        Ok(created) => created,
        // O app aberto roda como administrador e não pode ser avisado.
        Err(error) if error.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            return Ok(Instance::Other);
        }
        Err(error) => return Err(error.into()),
    };
    if existed {
        // Quem acabou de ser aberto pode trazer janelas para a frente e cede
        // esse direito. A falha apenas deixa a janela atrás das outras.
        // SAFETY: ver o topo do módulo.
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        signal(&open)?;
        return Ok(Instance::Other);
    }

    let stop = Arc::new(create_event(PCWSTR::null())?.0);
    let thread = thread::Builder::new().name("instance".into()).spawn({
        let stop = Arc::clone(&stop);
        move || listen(&open, &stop, &requests)
    })?;
    Ok(Instance::First(FirstInstance {
        stop,
        thread: Some(thread),
    }))
}

impl Drop for FirstInstance {
    fn drop(&mut self) {
        if let Err(error) = signal(&self.stop) {
            // Sem o sinal a thread não termina; esperar por ela travaria.
            wc_core::log!("não foi possível encerrar a instância única: {error}");
            return;
        }
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            wc_core::log!("a thread da instância única terminou com erro");
        }
    }
}

/// Um evento que volta ao normal ao ser atendido. O segundo valor informa se já
/// existia um com este nome.
fn create_event(name: PCWSTR) -> windows::core::Result<(OwnedHandle, bool)> {
    // SAFETY: ver o topo do módulo; o nome é nulo ou termina em zero.
    let handle = unsafe { CreateEventW(None, false, false, name) }?;
    // SAFETY: consulta feita logo após a criação, que a documentação define.
    let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    // SAFETY: o identificador acabou de ser criado e passa a ter este dono.
    let handle = unsafe { OwnedHandle::from_raw_handle(handle.0) };
    Ok((handle, existed))
}

fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

fn signal(event: &OwnedHandle) -> windows::core::Result<()> {
    // SAFETY: o identificador é válido enquanto `event` existir.
    unsafe { SetEvent(raw(event)) }
}

/// Repassa cada pedido de janela até receber o sinal de parada.
fn listen(open: &OwnedHandle, stop: &OwnedHandle, requests: &Sender<AppRequest>) {
    let events = [raw(open), raw(stop)];
    loop {
        // SAFETY: os dois identificadores vivem durante a espera.
        let signaled = unsafe { WaitForMultipleObjects(&events, false, INFINITE) };
        if signaled == WAIT_OBJECT_0 {
            // Falha apenas quando a interface já foi encerrada.
            let _ = requests.try_send(AppRequest::Open);
            continue;
        }
        if signaled.0 != WAIT_OBJECT_0.0 + 1 {
            wc_core::log!("a espera por outras cópias do app falhou");
        }
        return;
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use async_channel::Receiver;

    use super::*;

    /// Um nome próprio por teste, para não afetar o app aberto.
    fn name(test: &str) -> String {
        format!(r"Local\Win-Controlled.test-{}-{test}", std::process::id())
    }

    fn next(requests: &Receiver<AppRequest>) -> Option<AppRequest> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Ok(request) = requests.try_recv() {
                return Some(request);
            }
            thread::sleep(Duration::from_millis(5));
        }
        None
    }

    fn first(name: &str) -> (FirstInstance, Receiver<AppRequest>) {
        let (sender, requests) = async_channel::unbounded();
        match claim_named(name, sender).unwrap() {
            Instance::First(instance) => (instance, requests),
            Instance::Other => panic!("já havia uma instância"),
        }
    }

    #[test]
    fn another_copy_asks_the_open_one_to_show_its_window() {
        let name = name("open");
        let (_instance, requests) = first(&name);

        for _ in 0..2 {
            let (sender, _) = async_channel::unbounded();
            assert!(matches!(
                claim_named(&name, sender).unwrap(),
                Instance::Other
            ));
            assert_eq!(next(&requests), Some(AppRequest::Open));
        }
    }

    #[test]
    fn closing_the_app_frees_the_place() {
        let name = name("close");

        drop(first(&name));

        drop(first(&name));
    }
}
