//! Os diálogos de salvar e abrir do Windows. O disco é usado fora da thread da
//! interface.

use std::{env, io, path::PathBuf};

use gpui::{App, AppContext as _, PathPromptOptions, Task};
use wc_core::{backup, files::write_atomic};

/// Pergunta onde salvar `text`. `None` se o usuário desistiu.
pub fn save(name: String, text: io::Result<String>, cx: &mut App) -> Task<Option<io::Result<()>>> {
    let directory = env::var_os("USERPROFILE").map_or_else(PathBuf::new, PathBuf::from);
    let chosen = cx.prompt_for_new_path(&directory, Some(&name));
    cx.background_spawn(async move {
        let path = match chosen.await {
            Ok(Ok(path)) => path?,
            Ok(Err(error)) => return Some(Err(io::Error::other(error.to_string()))),
            Err(_) => return None,
        };
        Some(text.and_then(|text| write_atomic(&path, &text)))
    })
}

/// Pergunta qual arquivo abrir e devolve o conteúdo. `None` se o usuário
/// desistiu.
pub fn open(cx: &mut App) -> Task<Option<io::Result<String>>> {
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: None,
    });
    cx.background_spawn(async move {
        let paths = match chosen.await {
            Ok(Ok(paths)) => paths?,
            Ok(Err(error)) => return Some(Err(io::Error::other(error.to_string()))),
            Err(_) => return None,
        };
        Some(backup::read(paths.first()?))
    })
}
