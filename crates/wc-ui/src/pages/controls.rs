//! Página Controles: à esquerda a busca e a lista dos controles ligados, à
//! direita o escolhido.

use std::{sync::Arc, time::Duration};

use async_channel::Receiver;
use gpui::{
    AppContext as _, ClickEvent, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    Window, div, prelude::FluentBuilder as _, px,
};
use wc_core::{Connection, Controller, Controllers};

use super::{scaffold, search::matches};
use crate::{
    assets::IconName,
    components::{ScrollbarState, TextInput, TextInputEvent, Tooltip, icon, scroll_area},
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

const LIST_WIDTH: f32 = 280.;
/// Um aparelho chega em várias partes; a releitura espera todas.
const SETTLE: Duration = Duration::from_millis(700);

const fn connection_icon(connection: Connection) -> IconName {
    match connection {
        Connection::Bluetooth => IconName::Bluetooth,
        Connection::Dongle => IconName::Dongle,
        Connection::Cable => IconName::Cable,
        Connection::Unknown => IconName::Controller,
    }
}

const fn connection_label(connection: Connection, strings: &'static Strings) -> &'static str {
    match connection {
        Connection::Bluetooth => strings.connection_bluetooth,
        Connection::Dongle => strings.connection_dongle,
        Connection::Cable => strings.connection_cable,
        Connection::Unknown => strings.connection_unknown,
    }
}

/// Os controles que têm a busca no nome ou na conexão.
fn found<'a>(
    controllers: &'a [Controller],
    query: &str,
    strings: &'static Strings,
) -> Vec<&'a Controller> {
    controllers
        .iter()
        .filter(|controller| {
            let connection = connection_label(controller.connection, strings);
            matches(query, &[&controller.name, connection])
        })
        .collect()
}

/// O escolhido, se está na lista; senão, o primeiro dela.
fn shown<'a>(chosen: Option<&str>, found: &[&'a Controller]) -> Option<&'a Controller> {
    found
        .iter()
        .find(|controller| Some(controller.id.as_str()) == chosen)
        .or_else(|| found.first())
        .copied()
}

pub struct ControlsPage {
    source: Arc<dyn Controllers>,
    controllers: Vec<Controller>,
    /// A última leitura falhou.
    failed: bool,
    /// O identificador do controle escolhido.
    chosen: Option<String>,
    scroll: ScrollbarState,
    search: Entity<TextInput>,
    /// A leitura em andamento; uma nova cancela a anterior.
    reading: Option<Task<()>>,
    _watching: Task<()>,
    _search: Subscription,
}

impl ControlsPage {
    /// `changes` avisa que um dispositivo entrou ou saiu.
    pub fn new(
        source: Arc<dyn Controllers>,
        changes: Receiver<()>,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| TextInput::new(|strings| strings.controls_search, cx));
        let searching = cx.subscribe(&search, |_, _, _: &TextInputEvent, cx| cx.notify());
        let watching = cx.spawn(async move |this, cx| {
            while changes.recv().await.is_ok() {
                cx.background_executor().timer(SETTLE).await;
                // O que chegou durante a espera entra nesta mesma leitura.
                while changes.try_recv().is_ok() {}
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
            }
        });
        let mut page = Self {
            source,
            controllers: Vec::new(),
            failed: false,
            chosen: None,
            scroll: ScrollbarState::default(),
            search,
            reading: None,
            _watching: watching,
            _search: searching,
        };
        page.refresh(cx);
        page
    }

    /// Relê os controles fora da thread da interface.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let source = Arc::clone(&self.source);
        let list = cx.background_spawn(async move { source.list() });
        self.reading = Some(cx.spawn(async move |this, cx| {
            let result = list.await;
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                this.failed = result.is_err();
                match result {
                    Ok(controllers) => this.controllers = controllers,
                    Err(error) => {
                        wc_core::log!("não foi possível listar os controles: {error}");
                        this.controllers.clear();
                    }
                }
                cx.notify();
            });
        }));
    }

    fn choose(&mut self, id: String, cx: &mut Context<Self>) {
        self.chosen = Some(id);
        cx.notify();
    }
}

impl Render for ControlsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Settings::palette(window.appearance(), cx);
        let strings = Settings::strings(cx);
        let query = self.search.read(cx).content().to_string();
        let found = found(&self.controllers, &query, strings);
        let current = shown(self.chosen.as_deref(), &found);

        let items = found.iter().enumerate().map(|(index, controller)| {
            let id = controller.id.clone();
            controller_item(
                index,
                controller,
                current.is_some_and(|current| current.id == controller.id),
                strings,
                colors,
                cx.listener(move |this, _, _, cx| this.choose(id.clone(), cx)),
            )
        });
        let message = if self.failed {
            Some(strings.controls_error)
        } else if self.controllers.is_empty() {
            Some(strings.controls_empty)
        } else {
            found.is_empty().then_some(strings.controls_no_results)
        };
        let rows = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .pr(px(14.))
            .children(items)
            .when_some(message, |rows, message| {
                rows.child(
                    div()
                        .px(px(10.))
                        .text_color(colors.text_muted)
                        .child(message),
                )
            });

        let refresh = div()
            .id("controls-refresh")
            .size(px(34.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(9.))
            .border_1()
            .border_color(colors.border)
            .cursor_pointer()
            .hover(|style| style.bg(colors.hover))
            .tooltip(move |_, cx| cx.new(|_| Tooltip::new(strings.controls_refresh)).into())
            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx)))
            .child(icon(IconName::Refresh, 16., colors.text_secondary));

        let list = div()
            .w(px(LIST_WIDTH))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(10.))
            .border_r_1()
            .border_color(colors.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pr(px(14.))
                    .child(div().flex_1().min_w_0().child(self.search.clone()))
                    .child(refresh),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(scroll_area("controls-scroll", &self.scroll, colors, rows)),
            );

        let content = current.map(|controller| details(controller, strings, colors));

        scaffold(
            strings.nav_controls,
            strings.controls_subtitle,
            colors,
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap(px(18.))
                .child(list)
                .child(div().flex_1().min_w_0().h_full().children(content)),
        )
    }
}

/// Um controle na lista: ícone da conexão, nome e conexão.
fn controller_item(
    index: usize,
    controller: &Controller,
    active: bool,
    strings: &'static Strings,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let color = if active {
        colors.text
    } else {
        colors.text_muted
    };

    div()
        .id(("controller", index))
        .flex_none()
        .px(px(10.))
        .py(px(8.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(px(9.))
        .cursor_pointer()
        .when(active, |item| item.bg(colors.selected))
        .when(!active, |item| item.hover(|style| style.bg(colors.hover)))
        .on_click(on_click)
        .child(icon(connection_icon(controller.connection), 18., color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().child(controller.name.clone()))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(colors.text_muted)
                        .child(connection_label(controller.connection, strings)),
                ),
        )
}

/// O controle escolhido: nome e conexão.
fn details(
    controller: &Controller,
    strings: &'static Strings,
    colors: Palette,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .text_size(px(16.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(controller.name.clone()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_color(colors.text_muted)
                .child(icon(
                    connection_icon(controller.connection),
                    16.,
                    colors.text_muted,
                ))
                .child(connection_label(controller.connection, strings)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;

    fn controller(id: &str, name: &str, connection: Connection) -> Controller {
        Controller {
            id: id.into(),
            name: name.into(),
            connection,
        }
    }

    #[test]
    fn the_search_looks_at_the_name_and_the_connection() {
        let strings = Language::PortugueseBrazil.strings();
        let all = [
            controller("a", "8BitDo Ultimate", Connection::Dongle),
            controller("b", "DualSense", Connection::Bluetooth),
        ];

        assert_eq!(found(&all, "", strings).len(), 2);
        assert_eq!(found(&all, "8bit", strings), [&all[0]]);
        assert_eq!(found(&all, "bluetooth", strings), [&all[1]]);
        assert!(found(&all, "xbox", strings).is_empty());
    }

    #[test]
    fn a_controller_that_left_gives_way_to_the_first() {
        let a = controller("a", "A", Connection::Cable);
        let b = controller("b", "B", Connection::Cable);

        assert_eq!(shown(Some("b"), &[&a, &b]), Some(&b));
        assert_eq!(shown(Some("b"), &[&a]), Some(&a));
        assert_eq!(shown(None, &[]), None);
    }
}
