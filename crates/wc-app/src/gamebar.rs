//! A opção do Windows que abre a Xbox Game Bar pelo botão do controle. Fica no
//! registro do usuário, sem exigir administrador.

use std::io;

use windows_registry::CURRENT_USER;

const KEY: &str = r"SOFTWARE\Microsoft\GameBar";
const VALUE: &str = "UseNexusForGameBarEnabled";

/// Sem o valor gravado, o Windows a mantém ligada.
fn enabled_by(value: Option<u32>) -> bool {
    value != Some(0)
}

pub fn opens_with_the_controller() -> bool {
    let value = CURRENT_USER
        .open(KEY)
        .and_then(|key| key.get_u32(VALUE))
        .ok();
    enabled_by(value)
}

/// Só é chamada a pedido do usuário, pelo interruptor das configurações.
pub fn set(on: bool) -> io::Result<()> {
    CURRENT_USER
        .create(KEY)
        .and_then(|key| key.set_u32(VALUE, u32::from(on)))
        .map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_explicit_zero_turns_it_off() {
        assert!(enabled_by(None));
        assert!(enabled_by(Some(1)));
        assert!(!enabled_by(Some(0)));
    }
}
