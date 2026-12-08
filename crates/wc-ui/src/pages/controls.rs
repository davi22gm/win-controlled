//! Página Controles: à esquerda a busca e a lista dos controles ligados, à
//! direita o escolhido.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

mod config;
mod live;
mod manage;
mod transfer;

use async_channel::Receiver;
use gpui::{
    Animation, AnimationExt as _, AppContext as _, ClickEvent, Context, Entity, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Transformation, Window, div,
    ease_in_out, percentage, prelude::FluentBuilder as _, px,
};
use wc_core::{
    Connection, Controller, Controllers, NavigationStyle,
    controller::with_silenced,
    input::{Input, vendor_name},
    profile::{Config, Part},
};

use super::{scaffold, search::matches};
use crate::{
    assets::IconName,
    components::{ScrollbarState, TextInput, TextInputEvent, Tooltip, icon, scroll_area, switch},
    hub::Hub,
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

const LIST_WIDTH: f32 = 280.;
/// Um aparelho chega em várias partes; a releitura espera todas.
const SETTLE: Duration = Duration::from_millis(700);
/// Uma volta do ícone de atualizar. A leitura é rápida demais para se ver; o
/// giro mostra que ela aconteceu.
const SPIN: Duration = Duration::from_millis(600);
/// Quanto tempo o aviso fica na tela.
const TOAST: Duration = Duration::from_millis(2500);
const TOAST_FADE: Duration = Duration::from_millis(180);
/// Intervalo da leitura ao vivo, perto de um quadro da tela.
const POLL: Duration = Duration::from_millis(16);
/// Quanto o ponto continua aceso, para um toque rápido ser visto.
const GLOW: Duration = Duration::from_millis(250);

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
            let silenced = if controller.silenced {
                strings.controls_silenced
            } else {
                ""
            };
            matches(query, &[&controller.name, connection, silenced])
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

/// Um controle sendo lido. Descartar a tarefa fecha o aparelho.
#[derive(Default)]
struct Live {
    /// `None` até abrir.
    input: Option<Input>,
    /// A primeira leitura.
    rest: Input,
    /// Quando houve o último comando.
    touched: Option<Instant>,
    /// O ponto da lista está aceso.
    active: bool,
    failed: bool,
    _reading: Option<Task<()>>,
}

impl Live {
    /// Guarda uma leitura; diz se a tela precisa ser redesenhada.
    fn update(&mut self, input: Option<Input>, now: Instant) -> bool {
        if self.input.is_none() {
            self.rest = input.clone().unwrap_or_default();
        }
        if input
            .as_ref()
            .is_some_and(|input| input.is_active(&self.rest))
        {
            self.touched = Some(now);
        }
        let failed = input.is_none();
        let active = !failed
            && self
                .touched
                .is_some_and(|touched| now.duration_since(touched) < GLOW);
        let changed = self.input != input || self.active != active || self.failed != failed;
        (self.input, self.active, self.failed) = (input, active, failed);
        changed
    }
}

pub struct ControlsPage {
    source: Arc<dyn Controllers>,
    controllers: Vec<Controller>,
    /// A última leitura falhou.
    failed: bool,
    /// O identificador do controle escolhido.
    chosen: Option<String>,
    scroll: ScrollbarState,
    details_scroll: ScrollbarState,
    /// A janela do app está em foco; fora dele os controles não são lidos.
    focused: bool,
    /// Os controles abertos, pelo identificador.
    live: HashMap<String, Live>,
    /// O controle sendo silenciado ou reativado.
    changing: Option<String>,
    /// O controle cuja última mudança falhou.
    refused: Option<String>,
    search: Entity<TextInput>,
    /// O que foi mexido e ainda não salvo, por controle.
    drafts: HashMap<String, Config>,
    /// O que foi aplicado sem salvar, por controle. Só na memória: some ao
    /// cancelar, trocar de perfil ou fechar o app.
    applied: HashMap<String, Config>,
    /// A faixa sendo arrastada; verdadeiro para o limite de cima.
    dragging: Option<(Part, bool)>,
    /// A lista de perfis está aberta.
    profile_menu: bool,
    managing: Option<manage::Manage>,
    /// O campo de renomear um perfil.
    rename: Entity<TextInput>,
    _rename: Subscription,
    /// A busca do modal de perfis.
    profile_search: Entity<TextInput>,
    _profile_search: Subscription,
    /// Quantas leituras já houve; cada uma reinicia o giro.
    reads: usize,
    /// O giro em andamento.
    spinning: Option<Task<()>>,
    /// A próxima leitura concluída foi pedida pelo botão e deve ser avisada.
    announce: bool,
    /// O aviso na tela, até o tempo dele acabar.
    toast: Option<Task<()>>,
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
        let rename = cx.new(|cx| TextInput::new(|strings| strings.profile_name_hint, cx));
        let renaming = cx.subscribe(&rename, |this, _, event: &TextInputEvent, cx| {
            if *event == TextInputEvent::Submitted {
                this.finish_rename(cx);
            }
        });
        let profile_search = cx.new(|cx| TextInput::new(|strings| strings.profile_search, cx));
        let filtering = cx.subscribe(&profile_search, |_, _, _: &TextInputEvent, cx| cx.notify());
        let mut page = Self {
            profile_search,
            _profile_search: filtering,
            drafts: HashMap::new(),
            applied: HashMap::new(),
            dragging: None,
            profile_menu: false,
            managing: None,
            rename,
            _rename: renaming,
            source,
            controllers: Vec::new(),
            failed: false,
            chosen: None,
            scroll: ScrollbarState::default(),
            details_scroll: ScrollbarState::default(),
            focused: true,
            live: HashMap::new(),
            changing: None,
            refused: None,
            search,
            reads: 0,
            spinning: None,
            announce: false,
            toast: None,
            reading: None,
            _watching: watching,
            _search: searching,
        };
        page.refresh(cx);
        page
    }

    /// Relê os controles fora da thread da interface.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.spin(cx);
        let source = Arc::clone(&self.source);
        let remembered = Settings::preferences(cx).silenced_controllers.clone();
        let list = cx.background_spawn(async move { with_silenced(source.as_ref(), &remembered) });
        self.reading = Some(cx.spawn(async move |this, cx| {
            let result = list.await;
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                this.failed = result.is_err();
                // Quem falhou é reaberto: o aparelho pode ter reconectado.
                this.live.retain(|_, live| !live.failed);
                match result {
                    Ok(controllers) => this.controllers = controllers,
                    Err(error) => {
                        wc_core::log!("não foi possível listar os controles: {error}");
                        this.controllers.clear();
                    }
                }
                if std::mem::take(&mut this.announce) {
                    this.show_toast(cx);
                }
                cx.notify();
            });
        }));
    }

    /// O botão: relê e avisa quando terminar.
    fn reload(&mut self, cx: &mut Context<Self>) {
        self.announce = true;
        self.toast = None;
        self.refresh(cx);
    }

    fn show_toast(&mut self, cx: &mut Context<Self>) {
        self.toast = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST).await;
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                this.toast = None;
                cx.notify();
            });
        }));
    }

    /// Passa a ler os controles de `targets` e fecha os demais.
    fn follow(&mut self, targets: &[String], cx: &mut Context<Self>) {
        self.live.retain(|id, _| targets.contains(id));
        for id in targets {
            if !self.live.contains_key(id) {
                let live = Live {
                    _reading: Some(self.watch(id.clone(), cx)),
                    ..Live::default()
                };
                self.live.insert(id.clone(), live);
            }
        }
    }

    fn watch(&self, id: String, cx: &mut Context<Self>) -> Task<()> {
        let source = Arc::clone(&self.source);
        let opened = id.clone();
        let opening = cx.background_spawn(async move { source.open(&opened) });
        cx.spawn(async move |this, cx| {
            let mut reader = opening.await;
            loop {
                let result = match &mut reader {
                    Ok(reader) => reader.read(),
                    Err(error) => Err(std::io::Error::other(error.to_string())),
                };
                if let Err(error) = &result {
                    wc_core::log!("não foi possível ler o controle: {error}");
                }
                let input = result.ok();
                let failed = input.is_none();
                let alive = this.update(cx, |this, cx| {
                    if let Some(live) = this.live.get_mut(&id)
                        && live.update(input, Instant::now())
                    {
                        cx.notify();
                    }
                });
                if failed || alive.is_err() {
                    break;
                }
                cx.background_executor().timer(POLL).await;
            }
        })
    }

    /// Um jogo em primeiro plano não pode custar leitura e desenho aqui atrás.
    pub fn set_focused(&mut self, focused: bool, cx: &mut Context<Self>) {
        if self.focused != focused {
            self.focused = focused;
            if !focused {
                self.live.clear();
            }
            cx.notify();
        }
    }

    /// Fecha os controles quando a página ou a janela sai da tela.
    pub fn pause(&mut self) {
        self.live.clear();
        self.profile_menu = false;
        self.managing = None;
        self.dragging = None;
    }

    /// `Esc`: fecha o que estiver aberto por cima da página.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.profile_menu = false;
        self.close_manage(cx);
        cx.notify();
    }

    fn spin(&mut self, cx: &mut Context<Self>) {
        self.reads += 1;
        // Parado depois da volta, para ela não se repetir ao reabrir a página.
        self.spinning = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SPIN).await;
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                this.spinning = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Silencia um controle ativo ou reativa um silenciado.
    fn toggle_silenced(&mut self, controller: Controller, cx: &mut Context<Self>) {
        if self.changing.is_some() {
            return;
        }
        let silence = !controller.silenced;
        // Anotado antes: se o app fechar no meio, o controle não some da lista.
        if silence {
            Settings::remember_silenced(&controller, true, cx);
        }
        self.changing = Some(controller.id.clone());
        self.live.remove(&controller.id);
        self.refused = None;
        self.chosen = Some(controller.id.clone());
        let source = Arc::clone(&self.source);
        let id = controller.id.clone();
        let change = cx.background_spawn(async move { source.set_silenced(&id, silence) });
        cx.spawn(async move |this, cx| {
            let result = change.await;
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                this.changing = None;
                match result {
                    Ok(()) if !silence => Settings::remember_silenced(&controller, false, cx),
                    Ok(()) => {}
                    Err(error) => {
                        wc_core::log!("não foi possível alterar o controle: {error}");
                        this.refused = Some(controller.id.clone());
                    }
                }
                this.refresh(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn choose(&mut self, id: String, cx: &mut Context<Self>) {
        self.chosen = Some(id);
        self.profile_menu = false;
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
        // Todos os ativos são lidos, para o ponto de cada um na lista.
        let targets: Vec<String> = self
            .controllers
            .iter()
            .filter(|controller| {
                self.focused
                    && !controller.silenced
                    && self.changing.as_ref() != Some(&controller.id)
            })
            .map(|controller| controller.id.clone())
            .collect();
        // Antes de `follow`, que precisa da página inteira.
        let current = current.cloned();
        let found: Vec<Controller> = found.into_iter().cloned().collect();
        self.follow(&targets, cx);
        let current = current.as_ref();

        let items = found.iter().enumerate().map(|(index, controller)| {
            let id = controller.id.clone();
            controller_item(
                index,
                controller,
                current.is_some_and(|current| current.id == controller.id),
                self.live.get(&controller.id).map(|live| live.active),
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

        let arrows = icon(IconName::Refresh, 16., colors.text_secondary);
        let arrows = if self.spinning.is_some() {
            arrows
                .with_animation(
                    ("controls-spin", self.reads),
                    Animation::new(SPIN).with_easing(ease_in_out),
                    |arrows, progress| {
                        arrows.with_transformation(Transformation::rotate(percentage(progress)))
                    },
                )
                .into_any_element()
        } else {
            arrows.into_any_element()
        };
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
            .on_click(cx.listener(|this, _, _, cx| this.reload(cx)))
            .child(arrows);
        let refresh = Tooltip::new("controls-refresh", strings.controls_refresh, refresh);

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

        let content = current.map(|controller| {
            let input = self
                .live
                .get(&controller.id)
                .and_then(|live| live.input.clone());
            let failed = self
                .live
                .get(&controller.id)
                .is_some_and(|live| live.failed);
            let note = |text| div().text_color(colors.text_muted).child(text);
            let reading = input.filter(|_| !controller.silenced);
            // Sem leitura, um controle em repouso mantém os limites editáveis.
            let message = match &reading {
                Some(input) => Some(note_counts(input, strings, colors)),
                None if controller.silenced => Some(note(strings.test_silenced)),
                None => failed.then(|| note(strings.test_error)),
            };
            let input = reading.unwrap_or_else(resting);
            let triggers =
                self.render_triggers(&controller.id, &input.triggers, strings, colors, cx);
            let sticks = self.render_sticks(&controller.id, &input.sticks, strings, colors, cx);
            let adjusted = self.config(&controller.id, cx).apply(&input);
            let sidebar = Settings::preferences(cx).navigation == NavigationStyle::Sidebar;
            let beside = live::fits_beside(window.viewport_size().width.as_f32(), sidebar);
            let test = div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .children(message)
                .child(live::test(
                    &adjusted,
                    sticks,
                    triggers,
                    controller.vendor,
                    beside,
                    strings,
                    colors,
                ));
            let actions = self.render_actions(controller, strings, colors, window, cx);
            // Só os de Xbox têm o comando de vibração.
            let can_rumble = !controller.silenced
                && self
                    .live
                    .get(&controller.id)
                    .and_then(|live| live.input.as_ref())
                    .is_some_and(|input| input.xbox);
            let rumble = !Settings::preferences(cx)
                .muted_vibration
                .contains(&controller.id);
            let id = controller.id.clone();
            let vibration = div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(switch(
                    "controller-vibration",
                    can_rumble && rumble,
                    can_rumble,
                    None,
                    colors,
                    cx.listener(move |_, _, _, cx| {
                        Settings::set_vibration(&id, !rumble, cx);
                        if !rumble && let Some(hub) = Hub::global(cx) {
                            hub.read(cx).buzz_controller(&id);
                        }
                        cx.notify();
                    }),
                ))
                .child(strings.vibration_title)
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(colors.text_muted)
                        .child(strings.vibration_body),
                );
            details(controller, strings, colors)
                .child(actions)
                .child(vibration)
                .child(
                    div()
                        .pt(px(14.))
                        .text_size(px(14.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(strings.test_title),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(colors.warning)
                        .child(strings.config_preview_only),
                )
                .child(test)
                .pr(px(14.))
                .pb(px(8.))
        });
        let content = content
            .map(|content| scroll_area("controls-details", &self.details_scroll, colors, content));

        let toast = self.toast.is_some().then(|| {
            let (name, color, message) = if self.failed {
                (IconName::Close, colors.warning, strings.controls_error)
            } else {
                (IconName::Check, colors.accent, strings.controls_reloaded)
            };
            div()
                .absolute()
                .right(px(18.))
                .bottom(px(18.))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(14.))
                .py(px(10.))
                .rounded(px(10.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.raised)
                .shadow_md()
                .child(icon(name, 14., color))
                .child(message)
                .with_animation(
                    ("controls-toast", self.reads),
                    Animation::new(TOAST_FADE).with_easing(ease_in_out),
                    |toast, progress| toast.opacity(progress),
                )
        });

        let page = scaffold(
            strings.nav_controls,
            strings.controls_subtitle,
            colors,
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap(px(18.))
                .child(list)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .children(content),
                ),
        );

        let manage = self.render_manage(strings, colors, window, cx);
        let banner =
            current.and_then(|current| self.render_banner(&current.id, strings, colors, cx));

        div()
            .relative()
            .size_full()
            .child(page)
            .children(banner)
            .children(toast)
            .children(manage)
    }
}

/// Um controle padrão sem nada apertado, para quando não há leitura.
fn resting() -> Input {
    Input {
        xbox: true,
        buttons: vec![false; 11],
        dpad: Some([false; 4]),
        sticks: vec![Default::default(); 2],
        triggers: vec![0.; 2],
        axes: Vec::new(),
    }
}

/// Quantos botões, eixos e direcionais o controle declara.
fn note_counts(input: &Input, strings: &'static Strings, colors: Palette) -> gpui::Div {
    div()
        .text_size(px(12.))
        .text_color(colors.text_muted)
        .child(format!(
            "{}: {} · {}: {} · {}: {}",
            strings.test_buttons,
            input.buttons.len(),
            strings.test_axes,
            input.axis_count(),
            strings.test_dpads,
            usize::from(input.dpad.is_some()),
        ))
}

/// Fabricante, modelo e revisão; vazio se o aparelho não os informou.
fn model(controller: &Controller, strings: &'static Strings) -> Option<String> {
    if controller.vendor == 0 {
        return None;
    }
    let vendor = match vendor_name(controller.vendor) {
        Some(name) => format!("{name} ({:04X})", controller.vendor),
        None => format!("{:04X}", controller.vendor),
    };
    let mut text = format!(
        "{}: {vendor} · {}: {:04X}",
        strings.test_vendor, strings.test_model, controller.product,
    );
    // A revisão é escrita em BCD: 0x0114 é a 1.14.
    if controller.revision != 0 {
        let (major, minor) = (controller.revision >> 8, controller.revision & 0xff);
        text += &format!(" · {}: {major:x}.{minor:02x}", strings.test_revision);
    }
    Some(text)
}

/// Um controle na lista: ícone da conexão, nome e conexão.
fn controller_item(
    index: usize,
    controller: &Controller,
    active: bool,
    // `None` quando o controle não está sendo lido.
    input: Option<bool>,
    strings: &'static Strings,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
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
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(div().truncate().child(controller.name.clone()))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .child(
                            chip(colors.text_muted.opacity(0.45), colors.text_secondary)
                                .child(icon(
                                    connection_icon(controller.connection),
                                    12.,
                                    colors.text_secondary,
                                ))
                                .child(connection_label(controller.connection, strings)),
                        )
                        .when(controller.silenced, |chips| {
                            chips.child(
                                chip(colors.warning, colors.warning)
                                    .child(strings.controls_silenced),
                            )
                        }),
                ),
        )
        .children(input.map(|input| {
            div().size(px(9.)).flex_none().rounded_full().bg(if input {
                colors.success
            } else {
                colors.text_muted.opacity(0.35)
            })
        }))
}

/// Etiqueta pequena com borda.
fn chip(border: Hsla, text: Hsla) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(5.))
        .px(px(8.))
        .py(px(1.))
        .rounded_full()
        .border_1()
        .border_color(border)
        .text_size(px(11.))
        .text_color(text)
}

/// O controle escolhido: nome e conexão.
fn details(controller: &Controller, strings: &'static Strings, colors: Palette) -> gpui::Div {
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
        .child(
            div()
                .text_size(px(12.))
                .text_color(colors.text_muted)
                .child(format!("ID: {}", controller.id)),
        )
        .children(model(controller, strings).map(|text| {
            div()
                .text_size(px(12.))
                .text_color(colors.text_muted)
                .child(text)
        }))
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
            vendor: 0,
            product: 0,
            revision: 0,
            silenced: false,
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
