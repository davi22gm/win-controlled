//! A hora local informada pelo Windows.

// Chamada Win32 sem parâmetros, que só devolve uma estrutura.
#![allow(unsafe_code)]

use wc_core::backups::clock::LocalTime;
use windows::Win32::System::SystemInformation::GetLocalTime;

pub fn now() -> LocalTime {
    // SAFETY: a função não recebe ponteiros e sempre tem sucesso.
    let time = unsafe { GetLocalTime() };
    let part = |value: u16| u8::try_from(value).unwrap_or_default();
    LocalTime {
        year: time.wYear,
        month: part(time.wMonth),
        day: part(time.wDay),
        hour: part(time.wHour),
        minute: part(time.wMinute),
        second: part(time.wSecond),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_informs_a_plausible_time() {
        let time = now();
        assert!(time.year >= 2024 && (1..=12).contains(&time.month));
    }
}
