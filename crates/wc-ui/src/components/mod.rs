//! Componentes visuais reutilizáveis. Recebem a paleta e os dados e devolvem
//! elementos; só o campo de texto guarda estado.

mod button;
mod icon;
mod menu;
mod modal;
mod range_bar;
mod scroll;
mod select;
mod sidebar;
mod slider;
mod switch;
mod text_input;
mod title_bar;
mod toast;
mod tooltip;

pub use button::{ButtonStyle, button, icon_button, row_icon_button};
pub use icon::icon;
pub use menu::{menu, menu_choice, menu_item, popover};
pub use modal::modal;
pub use range_bar::range_bar;
pub use scroll::{ScrollbarState, scroll_area};
pub use select::select;
pub use sidebar::{nav_tab, sidebar_item};
pub use slider::slider;
pub use switch::switch;
pub use text_input::{TextInput, TextInputEvent, bind_keys as bind_text_input_keys};
pub use title_bar::{dialog_controls, title_bar_button, window_controls};
pub use toast::toast;
pub use tooltip::Tooltip;

/// Altura da barra de título.
pub const TITLE_BAR_HEIGHT: f32 = 44.;
/// Largura da barra lateral.
pub const SIDEBAR_WIDTH: f32 = 60.;
