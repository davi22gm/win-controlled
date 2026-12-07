//! A busca das páginas: ignora maiúsculas e acentos.

use std::ops::Range;

/// Sem busca, tudo aparece; com ela, o que a contém em algum dos textos.
pub fn matches(query: &str, texts: &[&str]) -> bool {
    let query = fold(query.trim());
    query.is_empty() || texts.iter().any(|text| fold(text).contains(&query))
}

/// Os trechos de `text` que têm a busca, em bytes, para destacá-los.
pub fn ranges(query: &str, text: &str) -> Vec<Range<usize>> {
    let query = fold(query.trim());
    if query.is_empty() {
        return Vec::new();
    }
    // O texto dobrado e, para cada byte dele, a letra original de onde veio: os
    // acentos mudam o tamanho em bytes.
    let mut folded = String::new();
    let mut origins = Vec::new();
    for (start, letter) in text.char_indices() {
        let before = folded.len();
        folded.push_str(&fold(letter.encode_utf8(&mut [0; 4])));
        origins.resize(
            origins.len() + folded.len() - before,
            start..start + letter.len_utf8(),
        );
    }
    folded
        .match_indices(&query)
        .map(|(at, found)| origins[at].start..origins[at + found.len() - 1].end)
        .collect()
}

/// Minúsculas e sem os acentos do português.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|letter| match letter {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_found_stretches_point_into_the_original_text() {
        let text = "Navegação e navegacao";
        let found: Vec<&str> = ranges(" NAVEGAÇÃO ", text)
            .into_iter()
            .map(|range| &text[range])
            .collect();
        assert_eq!(found, ["Navegação", "navegacao"]);
        assert!(ranges("", text).is_empty());
        assert!(ranges("disco", text).is_empty());
    }

    #[test]
    fn the_search_ignores_case_and_accents() {
        assert!(matches("", &["Bandeja"]));
        assert!(matches(" INICIALIZACAO ", &["Falha na inicialização"]));
        assert!(matches("ção", &["Navegacao"]));
        assert!(matches("tray", &["Fechar", "Minimize to tray"]));
        assert!(!matches("disco", &["Bandeja"]));
    }
}
