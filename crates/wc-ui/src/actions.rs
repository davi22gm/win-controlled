//! Ações e atalhos de teclado.
//!
//! Não há atalhos de navegação: só o `Esc`, que fecha o que estiver aberto, e os de edição de texto.

use gpui::{App, KeyBinding, actions};

use crate::components::bind_text_input_keys;

/// Contexto de teclado do elemento raiz.
pub const KEY_CONTEXT: &str = "Shell";

actions!(win_controlled, [DismissMenu]);

pub fn bind_keys(cx: &mut App) {
    bind_text_input_keys(cx);
    cx.bind_keys([KeyBinding::new("escape", DismissMenu, Some(KEY_CONTEXT))]);
}
