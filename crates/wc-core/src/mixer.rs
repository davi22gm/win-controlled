//! O volume geral e o de cada programa, mostrados no HUB.

use crate::windows::Thumbnail;

/// Quanto um passo do controle muda o volume.
pub const STEP: u8 = 5;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Channel {
    /// O programa; vazio no volume geral.
    pub key: String,
    /// O nome mostrado; vazio no volume geral, cujo nome é o do idioma.
    pub name: String,
    /// De 0 a 100.
    pub volume: u8,
    pub muted: bool,
    /// Está reproduzindo som agora.
    pub playing: bool,
}

/// Os volumes do sistema. `list` e `icon` podem demorar.
pub trait AudioMixer: Send + Sync {
    /// O geral primeiro e depois um por programa com áudio aberto.
    fn list(&self) -> Vec<Channel>;
    /// Muda o volume e tira o mudo.
    fn set_volume(&self, key: &str, volume: u8);
    /// O ícone do programa, em BGRA.
    fn icon(&self, key: &str) -> Option<Thumbnail>;
}

/// O que mostrar: o geral, os programas tocando e os que já apareceram (`seen`),
/// para um som pausado não sumir enquanto é ajustado. Na ordem de `seen`, os
/// novos no fim.
pub fn visible(all: Vec<Channel>, seen: &[Channel]) -> Vec<Channel> {
    let mut shown: Vec<Channel> = all
        .into_iter()
        .filter(|channel| {
            channel.key.is_empty()
                || channel.playing
                || seen.iter().any(|known| known.key == channel.key)
        })
        .collect();
    shown.sort_by_key(|channel| {
        if channel.key.is_empty() {
            return 0;
        }
        seen.iter()
            .position(|known| known.key == channel.key)
            .map_or(usize::MAX, |at| at + 1)
    });
    shown
}

/// O volume depois de um passo para cima ou para baixo.
pub fn stepped(volume: u8, up: bool) -> u8 {
    if up {
        volume.saturating_add(STEP).min(100)
    } else {
        volume.saturating_sub(STEP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(key: &str, playing: bool) -> Channel {
        Channel {
            key: key.into(),
            playing,
            ..Channel::default()
        }
    }

    #[test]
    fn a_paused_program_stays_and_the_order_does_not_jump() {
        let first = visible(
            vec![
                channel("", false),
                channel("b", true),
                channel("quiet", false),
            ],
            &[],
        );
        let keys = |list: &[Channel]| list.iter().map(|c| c.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys(&first), ["", "b"]);
        let next = visible(
            vec![channel("", false), channel("a", true), channel("b", false)],
            &first,
        );
        assert_eq!(keys(&next), ["", "b", "a"]);
    }

    #[test]
    fn steps_stay_in_range() {
        assert_eq!(stepped(98, true), 100);
        assert_eq!(stepped(3, false), 0);
        assert_eq!(stepped(50, true), 55);
    }
}
