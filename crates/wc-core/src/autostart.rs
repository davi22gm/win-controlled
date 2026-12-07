//! Abertura do app junto com o sistema.

use std::io;

/// Controle da inicialização automática.
///
/// A situação é guardada pelo próprio sistema, que o usuário também pode alterar
/// por fora do app; por isso ela não faz parte das preferências. As chamadas são
/// feitas na thread da interface e precisam ser rápidas.
pub trait Autostart {
    /// Se o sistema abrirá este app quando o usuário entrar.
    fn is_enabled(&self) -> io::Result<bool>;

    fn set_enabled(&self, enabled: bool) -> io::Result<()>;
}
