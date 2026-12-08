//! As janelas abertas no computador, mostradas no HUB, e a grade delas.

/// O máximo de colunas que o usuário pode escolher, e o padrão.
pub const MAX_COLUMNS: u8 = 6;
pub const DEFAULT_COLUMNS: u8 = 3;
/// Medidas de um cartão da grade, em pixels lógicos.
pub const CARD_WIDTH: f32 = 300.;
pub const CARD_GAP: f32 = 14.;
pub const MARGIN: f32 = 40.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenWindow {
    /// O identificador no sistema.
    pub id: isize,
    pub title: String,
    /// O nome do programa, sem extensão.
    pub app: String,
    pub minimized: bool,
}

/// Uma imagem pequena da janela: BGRA, de cima para baixo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// As janelas do sistema. `list` e `thumbnail` podem demorar e não devem rodar
/// na thread da interface.
pub trait Windows: Send + Sync {
    /// Como no Alt+Tab, da usada mais recentemente para a menos.
    fn list(&self) -> Vec<OpenWindow>;
    /// `None` se a janela não pode ser desenhada, como uma minimizada.
    fn thumbnail(&self, id: isize, width: u32, height: u32) -> Option<Thumbnail>;
    /// A janela de programa em primeiro plano, se houver uma.
    fn foreground(&self) -> Option<OpenWindow>;
    /// A que estava em foco antes da atual.
    fn previous(&self) -> Option<isize>;
    fn exists(&self, id: isize) -> bool;
    /// O nome do programa dono da janela.
    fn program(&self, id: isize) -> Option<String>;
    /// Traz a janela para a frente.
    fn activate(&self, id: isize);
    /// Pede à janela que feche, como o X dela: o programa pode perguntar se salva.
    fn close(&self, id: isize);
    /// Encerra à força o programa dono da janela. O que não foi salvo se perde.
    fn kill(&self, id: isize);
}

/// Quantas colunas cabem numa tela desta largura, até `max`; sempre ao menos uma.
pub fn columns(width: f32, max: u8) -> usize {
    let fit = ((width - 2. * MARGIN + CARD_GAP) / (CARD_WIDTH + CARD_GAP)).floor();
    (fit.max(1.) as usize).min(usize::from(max.clamp(1, MAX_COLUMNS)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
    Left,
    Right,
}

/// Para onde um passo na grade leva.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reached {
    Tile(usize),
    /// Saiu por cima da primeira linha ou por baixo da última.
    Above,
    Below,
    /// Passou da última coluna à direita.
    Beside,
}

/// Um passo a partir de `index`, numa grade de `count` cartões.
pub fn step(index: usize, count: usize, columns: usize, step: Step) -> Reached {
    let last = count.saturating_sub(1);
    let columns = columns.max(1);
    let index = index.min(last);
    Reached::Tile(match step {
        Step::Left => index.saturating_sub(1),
        Step::Right if index == last || (index + 1).is_multiple_of(columns) => {
            return Reached::Beside;
        }
        Step::Right => index + 1,
        Step::Up if index < columns => return Reached::Above,
        Step::Up => index - columns,
        Step::Down if index + columns <= last => index + columns,
        // A última linha pode ser mais curta que a de cima.
        Step::Down if index / columns < last / columns => last,
        Step::Down => return Reached::Below,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_columns_follow_the_screen_up_to_the_limit() {
        assert_eq!(columns(300., 3), 1);
        assert_eq!(columns(700., 3), 2);
        assert_eq!(columns(1920., 3), 3);
        assert_eq!(columns(1920., 6), 5);
        assert_eq!(columns(1920., 0), 1);
    }

    #[test]
    fn steps_cross_rows_and_leave_at_the_ends() {
        // Cinco cartões em três colunas.
        assert_eq!(step(0, 5, 3, Step::Up), Reached::Above);
        assert_eq!(step(1, 5, 3, Step::Down), Reached::Tile(4));
        assert_eq!(step(2, 5, 3, Step::Down), Reached::Tile(4));
        assert_eq!(step(4, 5, 3, Step::Down), Reached::Below);
        assert_eq!(step(4, 5, 3, Step::Right), Reached::Beside);
        assert_eq!(step(2, 5, 3, Step::Right), Reached::Beside);
        assert_eq!(step(0, 5, 3, Step::Right), Reached::Tile(1));
        assert_eq!(step(3, 5, 3, Step::Left), Reached::Tile(2));
        // A seleção de uma janela que fechou volta para a grade.
        assert_eq!(step(9, 2, 3, Step::Left), Reached::Tile(0));
    }
}
