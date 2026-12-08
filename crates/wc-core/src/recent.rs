//! As sugestões recentes do teclado virtual: palavras e combinações já usadas.

use serde::{Deserialize, Serialize};

use crate::{
    hub::key_name,
    keyboard::{Output, Preview},
};

/// Quantas são guardadas.
pub const MAX_RECENT: usize = 25;
/// Palavras fora destes tamanhos não valem como sugestão.
const WORD: std::ops::RangeInclusive<usize> = 2..=40;

/// Uma palavra (`text`) ou uma combinação (`key` e `modifiers`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recent {
    pub text: String,
    pub key: u16,
    pub modifiers: Vec<u16>,
}

impl Recent {
    fn word(text: &str) -> Option<Self> {
        WORD.contains(&text.chars().count()).then(|| Self {
            text: text.to_string(),
            ..Self::default()
        })
    }

    pub fn label(&self) -> String {
        if !self.text.is_empty() {
            return self.text.clone();
        }
        self.modifiers
            .iter()
            .chain([&self.key])
            .map(|&key| key_name(key))
            .collect::<Vec<_>>()
            .join(" + ")
    }

    /// O que enviar para repeti-la.
    pub fn outputs(&self) -> Vec<Output> {
        if self.text.is_empty() {
            vec![Output::Tap {
                key: self.key,
                modifiers: self.modifiers.clone(),
            }]
        } else {
            self.text.chars().map(Output::Char).collect()
        }
    }
}

/// A palavra que está sendo digitada, logo antes do cursor.
fn current_word(typed: &Preview) -> Option<Recent> {
    let before = typed.before();
    let word = before
        .rsplit(|letter: char| letter.is_whitespace() || ",.!?;:()\"".contains(letter))
        .next()?;
    Recent::word(word)
}

/// O que vale lembrar ao enviar `output`, com o texto de antes dele: uma
/// combinação, ou a palavra que ele encerra.
pub fn worth_keeping(typed: &Preview, output: &Output) -> Option<Recent> {
    match output {
        // Só com Shift é apenas uma letra ou uma seleção.
        Output::Tap { key, modifiers } if modifiers.iter().any(|&held| held != 0x10) => {
            Some(Recent {
                text: String::new(),
                key: *key,
                modifiers: modifiers.clone(),
            })
        }
        // Espaço, Enter e Tab encerram a palavra, assim como a pontuação.
        Output::Tap { key, modifiers }
            if modifiers.is_empty() && [0x20, 0x0d, 0x09].contains(key) =>
        {
            current_word(typed)
        }
        Output::Char(letter) if ",.!?;:".contains(*letter) => current_word(typed),
        Output::Close => current_word(typed),
        _ => None,
    }
}

/// Põe na frente, sem repetir, e descarta o que passar do limite.
pub fn remember(all: &mut Vec<Recent>, item: Recent) {
    all.retain(|other| *other != item);
    all.insert(0, item);
    all.truncate(MAX_RECENT);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_end_at_spaces_and_punctuation_and_combos_are_kept() {
        let mut typed = Preview::default();
        let mut all = Vec::new();
        let space = Output::Tap {
            key: 0x20,
            modifiers: Vec::new(),
        };
        let copy = Output::Tap {
            key: 0x43,
            modifiers: vec![0x11],
        };
        let outputs: Vec<Output> = "ola, mundo"
            .chars()
            .map(Output::Char)
            .chain([space, copy])
            .collect();
        for output in outputs {
            if let Some(item) = worth_keeping(&typed, &output) {
                remember(&mut all, item);
            }
            typed.apply(&output);
        }
        let labels: Vec<String> = all.iter().map(Recent::label).collect();
        assert_eq!(labels, ["Ctrl + C", "mundo", "ola"]);
        assert_eq!(all[1].outputs().len(), 5);
    }

    #[test]
    fn the_newest_comes_first_without_repeats_up_to_the_limit() {
        let mut all = Vec::new();
        for number in 0..40 {
            remember(&mut all, Recent::word(&format!("p{number}")).unwrap());
        }
        remember(&mut all, Recent::word("p30").unwrap());
        assert_eq!(all.len(), MAX_RECENT);
        assert_eq!(all[0].text, "p30");
        assert_eq!(all.iter().filter(|item| item.text == "p30").count(), 1);
        assert!(Recent::word("a").is_none());
    }
}
