//! Ícone do app na bandeja do sistema, a janela que ele recolhe e os pedidos
//! feitos de fora dela.

/// Identificador de uma janela no sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowId(pub isize);

/// Textos do menu do ícone, no idioma da interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayLabels {
    pub open: &'static str,
    pub quit: &'static str,
}

/// O que o usuário pede de fora da janela: pelo ícone na bandeja ou abrindo o
/// app de novo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppRequest {
    /// Mostrar a janela.
    Open,
    /// Encerrar o app.
    Quit,
}

/// A bandeja do sistema, fornecida por quem monta o app. Os métodos são chamados
/// na thread da interface e não podem bloquear.
pub trait Tray {
    /// Falso enquanto o ícone não estiver na bandeja; sem ele a janela não deve
    /// ser escondida, ou o usuário não teria como trazê-la de volta.
    fn is_available(&self) -> bool;
    fn set_labels(&self, labels: TrayLabels);
    fn is_minimized(&self, window: WindowId) -> bool;
    /// Tira a janela da tela e da barra de tarefas.
    fn hide_window(&self, window: WindowId);
    /// Traz de volta uma janela escondida ou minimizada.
    fn show_window(&self, window: WindowId);
}
