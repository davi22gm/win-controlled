//! A janela do assistente, no mesmo estilo do app: barra de título própria,
//! painel lateral sobre o fundo e um cartão arredondado com o conteúdo.

use std::{
    cmp::Ordering as Relation,
    path::PathBuf,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Bounds, ClickEvent, Context,
    FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    TitlebarOptions, Window, WindowControlArea, WindowOptions, div, ease_out_quint,
    prelude::FluentBuilder as _, px, relative, size,
};
use wc_core::ThemePreference;
use wc_ui::kit::{
    Assets, FONT_FAMILY, IconName, Palette, TITLE_BAR_HEIGHT, ThemeMode, dialog_controls, icon,
    primary_button, secondary_button, switch,
};

use crate::{
    install::{self, InstallOptions, Progress, Step},
    strings::{self, Strings},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Install,
    Uninstall,
}

#[derive(Debug, Clone, PartialEq)]
enum Stage {
    Welcome,
    Options,
    Working,
    Done,
    Failed(String),
}

/// O que fazer com uma instalação já existente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Update,
    Repair,
    Uninstall,
}

enum Message {
    Progress(Progress),
    Finished(Result<(), String>),
}

const WINDOW_SIZE: (f32, f32) = (800., 540.);
const SIDE_WIDTH: f32 = 252.;
const FADE: Duration = Duration::from_millis(180);
/// Pausa depois de cada etapa, para dar tempo de ler o que está acontecendo.
const STEP_PAUSE: Duration = Duration::from_millis(260);

pub fn run(mode: Mode) -> ExitCode {
    let failed = Arc::new(AtomicBool::new(false));
    let failed_in_app = Arc::clone(&failed);

    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            let options = WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some(strings::for_system().setup_title.into()),
                    // A barra de título é desenhada pelo instalador.
                    appears_transparent: true,
                    ..Default::default()
                }),
                is_resizable: false,
                app_id: Some("WinControlled-setup".into()),
                ..Default::default()
            };

            if let Err(error) = cx.open_window(options, |window, cx| {
                cx.new(|cx| Setup::new(mode, window, cx))
            }) {
                eprintln!("WinControlled-setup: não foi possível abrir a janela: {error}");
                failed_in_app.store(true, Ordering::Relaxed);
                cx.quit();
                return;
            }
            // Fechar a janela encerra o instalador.
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });

    if failed.load(Ordering::Relaxed) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

struct Setup {
    mode: Mode,
    strings: &'static Strings,
    stage: Stage,
    /// Pasta de uma instalação anterior: o assistente vira uma atualização.
    previous: Option<PathBuf>,
    /// Como esta versão se compara à instalada; `None` sem instalação ou versão ilegível.
    relation: Option<Relation>,
    installed_version: Option<String>,
    choice: Choice,
    dir: PathBuf,
    desktop_shortcut: bool,
    autostart: bool,
    launch: bool,
    remove_settings: bool,
    step: Option<Step>,
    files: f32,
    /// Cliques em cada interruptor; cada um reinicia a animação dele.
    flips: [usize; 4],
    _appearance: Subscription,
}

impl Setup {
    fn new(mode: Mode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let previous = install::installed_dir();
        let dir = previous.clone().unwrap_or_else(install::default_dir);
        let installed_version = previous.as_ref().and_then(|_| install::installed_version());
        // Ordem da versão que o instalador traz em relação à instalada.
        let relation = installed_version
            .as_deref()
            .and_then(|installed| install::compare_versions(install::VERSION, installed));
        let choice = if relation == Some(Relation::Greater) {
            Choice::Update
        } else {
            Choice::Repair
        };

        // Durante o trabalho, fechar a janela deixaria a instalação pela metade.
        let setup = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            setup
                .update(cx, |this, _| this.stage != Stage::Working)
                .unwrap_or(true)
        });

        Self {
            mode,
            strings: strings::for_system(),
            stage: Stage::Welcome,
            previous,
            relation,
            installed_version,
            choice,
            dir,
            desktop_shortcut: true,
            autostart: false,
            launch: true,
            remove_settings: false,
            step: None,
            files: 0.,
            flips: [0; 4],
            _appearance: cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
        }
    }

    /// Já há uma instalação: o assistente oferece atualizar, reparar ou remover.
    fn maintenance(&self) -> bool {
        self.mode == Mode::Install && self.previous.is_some()
    }

    fn can_update(&self) -> bool {
        self.relation == Some(Relation::Greater)
    }

    /// Confirma a escolha da tela inicial de uma instalação existente.
    fn apply_choice(&mut self, cx: &mut Context<Self>) {
        if self.choice == Choice::Uninstall {
            self.mode = Mode::Uninstall;
            self.go(Stage::Welcome, cx);
        } else {
            self.start(cx);
        }
    }

    fn go(&mut self, stage: Stage, cx: &mut Context<Self>) {
        self.stage = stage;
        cx.notify();
    }

    fn toggle(&mut self, index: usize, cx: &mut Context<Self>) {
        match index {
            0 => self.desktop_shortcut = !self.desktop_shortcut,
            1 => self.autostart = !self.autostart,
            2 => self.launch = !self.launch,
            _ => self.remove_settings = !self.remove_settings,
        }
        self.flips[index] += 1;
        cx.notify();
    }

    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::new_static(self.strings.folder_prompt)),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(chosen) = paths.into_iter().next() else {
                return;
            };
            // A pasta escolhida ganha uma subpasta própria, para o app nunca
            // se misturar com arquivos de outros programas.
            let dir = if chosen
                .file_name()
                .is_some_and(|name| name == install::APP_NAME)
            {
                chosen
            } else {
                chosen.join(install::APP_NAME)
            };
            // A falha só ocorre se a janela já foi fechada.
            let _ = this.update(cx, |this, cx| {
                this.dir = dir;
                cx.notify();
            });
        })
        .detach();
    }

    /// Faz o trabalho em outra thread e acompanha o andamento por um canal.
    fn start(&mut self, cx: &mut Context<Self>) {
        self.stage = Stage::Working;
        self.step = None;
        self.files = 0.;
        cx.notify();

        let (sender, receiver) = async_channel::unbounded();
        let mode = self.mode;
        let dir = match mode {
            Mode::Install => self.dir.clone(),
            Mode::Uninstall => self.previous.clone().unwrap_or_else(install::default_dir),
        };
        let options = InstallOptions {
            dir: dir.clone(),
            // Atualizar ou reparar preserva o que o usuário já tinha escolhido.
            desktop_shortcut: if self.maintenance() {
                install::desktop_shortcut_exists()
            } else {
                self.desktop_shortcut
            },
            autostart: !self.maintenance() && self.autostart,
        };
        let remove_settings = self.remove_settings;

        thread::spawn(move || {
            let report = |progress: Progress| {
                // O envio só falha quando a janela já foi encerrada.
                let _ = sender.send_blocking(Message::Progress(progress));
                if matches!(progress, Progress::Started(_)) {
                    thread::sleep(STEP_PAUSE);
                }
            };
            let result = match mode {
                Mode::Install => install::install(&options, &report),
                Mode::Uninstall => install::uninstall(&dir, remove_settings, &report),
            };
            let _ = sender.send_blocking(Message::Finished(result.map_err(|e| e.to_string())));
        });

        cx.spawn(async move |this, cx| {
            while let Ok(message) = receiver.recv().await {
                let finished = matches!(message, Message::Finished(_));
                if this.update(cx, |this, cx| this.apply(message, cx)).is_err() || finished {
                    break;
                }
            }
        })
        .detach();
    }

    fn apply(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Progress(Progress::Started(step)) => self.step = Some(step),
            Message::Progress(Progress::Files(done)) => self.files = done,
            Message::Finished(Ok(())) => self.stage = Stage::Done,
            Message::Finished(Err(error)) => self.stage = Stage::Failed(error),
        }
        cx.notify();
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Install && self.launch && self.stage == Stage::Done {
            install::launch(&self.dir);
        }
        cx.quit();
    }

    /// Quanto do trabalho já foi feito, de 0 a 1.
    fn overall(&self) -> f32 {
        if self.stage == Stage::Done {
            return 1.;
        }
        match self.step {
            None => 0.,
            Some(Step::CloseApp) => 0.06,
            Some(Step::Files) => 0.12 + 0.6 * self.files,
            Some(Step::Shortcuts) => 0.8,
            Some(Step::Registry) => 0.92,
        }
    }

    /// Posição do estágio atual na lista lateral.
    fn current_index(&self) -> usize {
        match (self.mode, &self.stage) {
            (_, Stage::Welcome) => 0,
            (Mode::Install, Stage::Options) => 1,
            (Mode::Install, Stage::Working | Stage::Failed(_)) if self.maintenance() => 1,
            (Mode::Install, Stage::Done) if self.maintenance() => 2,
            (Mode::Install, Stage::Working | Stage::Failed(_)) => 2,
            (Mode::Install, Stage::Done) => 3,
            (Mode::Uninstall, Stage::Options | Stage::Working | Stage::Failed(_)) => 1,
            (Mode::Uninstall, Stage::Done) => 2,
        }
    }

    fn side_steps(&self) -> Vec<&'static str> {
        let s = self.strings;
        match self.mode {
            Mode::Install if self.maintenance() => {
                vec![s.step_welcome, s.step_install, s.step_done]
            }
            Mode::Install => vec![s.step_welcome, s.step_options, s.step_install, s.step_done],
            Mode::Uninstall => vec![s.step_confirm, s.step_remove, s.step_done],
        }
    }
}

impl Render for Setup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = ThemeMode::resolve(ThemePreference::System, window.appearance()).palette();
        let s = self.strings;
        let title = match self.mode {
            Mode::Install => s.setup_title,
            Mode::Uninstall => s.uninstall_title,
        };

        let content = match &self.stage {
            Stage::Welcome => match self.mode {
                Mode::Install => self.welcome(colors, cx),
                Mode::Uninstall => self.confirm_removal(colors, cx),
            },
            Stage::Options => self.options(colors, cx),
            Stage::Working => self.working(colors),
            Stage::Done => self.done(colors, cx),
            Stage::Failed(error) => self.failed(error, colors),
        };
        // Um identificador por estágio reinicia a transição a cada mudança.
        let content = div().size_full().child(content).with_animation(
            ("stage", self.current_index() * 10 + self.stage_code()),
            Animation::new(FADE).with_easing(ease_out_quint()),
            |content, progress| content.opacity(progress),
        );

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.background)
            .text_color(colors.text)
            .text_size(px(13.))
            .font_family(FONT_FAMILY)
            .child(
                div()
                    .id("title-bar")
                    .window_control_area(WindowControlArea::Drag)
                    .h(px(TITLE_BAR_HEIGHT))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .pl(px(20.))
                            .text_size(px(12.5))
                            .text_color(colors.text_secondary)
                            .child(title),
                    )
                    .child(div().flex_1())
                    .child(dialog_controls(colors)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.side_panel(colors))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .mr(px(8.))
                            .mb(px(8.))
                            .overflow_hidden()
                            .rounded(px(14.))
                            .border_1()
                            .border_color(colors.border)
                            .bg(colors.surface)
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .px(px(36.))
                                    .pt(px(30.))
                                    .child(content),
                            )
                            .children(self.footer(colors, cx)),
                    ),
            )
    }
}

// Painel lateral.
impl Setup {
    fn stage_code(&self) -> usize {
        match self.stage {
            Stage::Welcome => 0,
            Stage::Options => 1,
            Stage::Working => 2,
            Stage::Done => 3,
            Stage::Failed(_) => 4,
        }
    }

    fn side_panel(&self, colors: Palette) -> impl IntoElement {
        let current = self.current_index();
        let steps = self
            .side_steps()
            .into_iter()
            .enumerate()
            .map(|(index, label)| {
                let done = index < current || self.stage == Stage::Done;
                let active = index == current && !done;
                let (circle_bg, circle_border, glyph) = if done {
                    (colors.accent, colors.accent, colors.on_accent)
                } else if active {
                    (colors.selected, colors.accent, colors.accent)
                } else {
                    (colors.background, colors.border, colors.text_muted)
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(24.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_1()
                            .border_color(circle_border)
                            .bg(circle_bg)
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(glyph)
                            .child(if done {
                                icon(IconName::Check, 13., glyph).into_any_element()
                            } else {
                                div().child((index + 1).to_string()).into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .when(active, |label| label.font_weight(FontWeight::SEMIBOLD))
                            .text_color(if active {
                                colors.text
                            } else if done {
                                colors.text_secondary
                            } else {
                                colors.text_muted
                            })
                            .child(label),
                    )
            });

        div()
            .w(px(SIDE_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .px(px(28.))
            .pt(px(14.))
            .pb(px(28.))
            .gap(px(36.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(
                        div()
                            .size(px(58.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(17.))
                            .border_1()
                            .border_color(colors.border)
                            .bg(colors.raised)
                            .child(icon(IconName::Logo, 32., colors.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(22.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(install::APP_NAME),
                            )
                            .child(
                                div()
                                    .text_color(colors.text_secondary)
                                    .child(self.strings.tagline),
                            ),
                    ),
            )
            .child(div().flex().flex_col().gap(px(16.)).children(steps))
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(colors.text_muted)
                    .child(format!("v{}", install::VERSION)),
            )
    }
}

// Conteúdo de cada estágio.
impl Setup {
    fn welcome(&self, colors: Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = self.strings;
        if self.maintenance() {
            return self.existing(colors, cx);
        }
        let (title, body) = (s.welcome_title, s.welcome_body);
        let feature = |glyph: IconName, text: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(
                    div()
                        .size(px(34.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(10.))
                        .bg(colors.selected)
                        .child(icon(glyph, 17., colors.accent)),
                )
                .child(div().text_size(px(13.5)).child(text))
        };

        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(heading(title, body, colors))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(feature(IconName::Controller, s.feature_controllers))
                    .child(feature(IconName::Keyboard, s.feature_hub))
                    .child(feature(IconName::Camera, s.feature_screenshots)),
            )
            .into_any_element()
    }

    /// Tela inicial quando o WinControlled já está instalado.
    fn existing(&self, colors: Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = self.strings;
        let title = match self.relation {
            Some(Relation::Greater) => s.installed_update,
            Some(Relation::Less) => s.installed_newer,
            _ => s.installed_same,
        };
        let versions = format!(
            "{}: v{}  ·  {}: v{}",
            s.label_installed,
            self.installed_version.as_deref().unwrap_or("?"),
            s.label_this,
            install::VERSION
        );
        let repair_hint = if self.relation == Some(Relation::Less) {
            s.choice_repair_newer_hint
        } else {
            s.choice_repair_hint
        };

        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(heading(title, versions, colors))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .when(self.can_update(), |list| {
                        list.child(self.choice_row(
                            Choice::Update,
                            IconName::Refresh,
                            s.choice_update,
                            s.choice_update_hint,
                            colors,
                            cx,
                        ))
                    })
                    .child(self.choice_row(
                        Choice::Repair,
                        IconName::Settings,
                        s.choice_repair,
                        repair_hint,
                        colors,
                        cx,
                    ))
                    .child(self.choice_row(
                        Choice::Uninstall,
                        IconName::Close,
                        s.choice_uninstall,
                        s.choice_uninstall_hint,
                        colors,
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn choice_row(
        &self,
        choice: Choice,
        glyph: IconName,
        title: &'static str,
        hint: &'static str,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.choice == choice;
        div()
            .id(("choice", choice as usize))
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(16.))
            .py(px(13.))
            .rounded(px(12.))
            .border_1()
            .border_color(if selected {
                colors.accent
            } else {
                colors.border
            })
            .bg(if selected {
                colors.selected
            } else {
                colors.raised
            })
            .cursor_pointer()
            .hover(|style| style.bg(colors.hover))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.choice = choice;
                cx.notify();
            }))
            .child(
                div()
                    .size(px(34.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.))
                    .bg(colors.background)
                    .child(icon(glyph, 17., colors.accent)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(colors.text_secondary)
                            .child(hint),
                    ),
            )
            .child(
                div()
                    .size(px(18.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(if selected {
                        colors.accent
                    } else {
                        colors.text_muted
                    })
                    .when(selected, |radio| {
                        radio.child(div().size(px(8.)).rounded_full().bg(colors.accent))
                    }),
            )
    }

    fn options(&self, colors: Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = self.strings;
        let location = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(colors.text_secondary)
                    .child(s.location),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(34.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .rounded(px(9.))
                            .border_1()
                            .border_color(colors.border)
                            .bg(colors.raised)
                            .child(icon(IconName::Folder, 16., colors.text_secondary))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(self.dir.display().to_string()),
                            ),
                    )
                    .child(secondary_button(
                        "change-folder",
                        s.change,
                        colors,
                        cx.listener(|this, _, _, cx| this.choose_folder(cx)),
                    )),
            );

        div()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(heading(s.options_title, s.options_body, colors))
            .child(location)
            .child(self.option_row(
                0,
                "opt-desktop",
                s.desktop_shortcut,
                s.desktop_shortcut_hint,
                self.desktop_shortcut,
                colors,
                cx,
            ))
            .child(self.option_row(
                1,
                "opt-autostart",
                s.autostart,
                s.autostart_hint,
                self.autostart,
                colors,
                cx,
            ))
            .into_any_element()
    }

    fn confirm_removal(&self, colors: Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = self.strings;
        div()
            .flex()
            .flex_col()
            .gap(px(26.))
            .child(heading(s.uninstall_title_ask, s.uninstall_body, colors))
            .child(self.option_row(
                3,
                "opt-settings",
                s.remove_settings,
                s.remove_settings_hint,
                self.remove_settings,
                colors,
                cx,
            ))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn option_row(
        &self,
        index: usize,
        id: &'static str,
        title: &'static str,
        hint: &'static str,
        on: bool,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let flip = Some(self.flips[index]).filter(|flips| *flips > 0);
        div()
            .id(("row", index))
            .flex()
            .items_center()
            .gap(px(16.))
            .px(px(16.))
            .py(px(13.))
            .rounded(px(12.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.raised)
            .cursor_pointer()
            .hover(|style| style.bg(colors.hover))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle(index, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(colors.text_secondary)
                            .child(hint),
                    ),
            )
            .child(switch(id, on, true, flip, colors, |_, _, _| {}))
    }

    fn working(&self, colors: Palette) -> AnyElement {
        let s = self.strings;
        let (title, labels) = match self.mode {
            Mode::Install => (
                match (self.maintenance(), self.choice) {
                    (true, Choice::Update) => s.updating_title,
                    (true, _) => s.repairing_title,
                    _ => s.installing_title,
                },
                [s.task_close, s.task_copy, s.task_shortcuts, s.task_register],
            ),
            Mode::Uninstall => (
                s.removing_title,
                [
                    s.task_close,
                    s.task_delete,
                    s.task_shortcuts_remove,
                    s.task_unregister,
                ],
            ),
        };
        let current = self
            .step
            .and_then(|step| Step::ALL.iter().position(|candidate| *candidate == step));

        let tasks = labels.into_iter().enumerate().map(|(index, label)| {
            let done = current.is_some_and(|current| index < current);
            let active = current == Some(index);
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .size(px(20.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(if done {
                            icon(IconName::Check, 16., colors.success).into_any_element()
                        } else {
                            div()
                                .size(px(if active { 9. } else { 7. }))
                                .rounded_full()
                                .bg(if active { colors.accent } else { colors.border })
                                .into_any_element()
                        }),
                )
                .child(
                    div()
                        .text_color(if active {
                            colors.text
                        } else if done {
                            colors.text_secondary
                        } else {
                            colors.text_muted
                        })
                        .child(label),
                )
        });

        div()
            .flex()
            .flex_col()
            .gap(px(26.))
            .child(heading(title, s.working_body, colors))
            .child(progress_bar(self.overall(), colors))
            .child(div().flex().flex_col().gap(px(14.)).children(tasks))
            .into_any_element()
    }

    fn done(&self, colors: Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = self.strings;
        let (title, body) = match self.mode {
            Mode::Install if self.maintenance() => (
                if self.choice == Choice::Update {
                    s.updated_title
                } else {
                    s.repaired_title
                },
                s.ready_body,
            ),
            Mode::Install => (s.done_title, s.done_body),
            Mode::Uninstall => (s.removed_title, s.removed_body),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(26.))
            .child(badge(IconName::Check, colors.success))
            .child(heading(title, body, colors))
            .when(self.mode == Mode::Install, |content| {
                content.child(self.option_row(
                    2,
                    "opt-launch",
                    s.launch,
                    "",
                    self.launch,
                    colors,
                    cx,
                ))
            })
            .into_any_element()
    }

    fn failed(&self, error: &str, colors: Palette) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(26.))
            .child(badge(IconName::Warning, colors.warning))
            .child(heading(self.strings.failed_title, "", colors))
            .child(
                div()
                    .px(px(16.))
                    .py(px(12.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(colors.warning)
                    .bg(colors.raised)
                    .text_color(colors.text_secondary)
                    .child(error.to_owned()),
            )
            .into_any_element()
    }
}

// Rodapé com os botões.
impl Setup {
    fn footer(&self, colors: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = self.strings;
        let cancel = || secondary_button("cancel", s.cancel, colors, cx_quit()).into_any_element();
        let (left, right): (Option<AnyElement>, AnyElement) = match (&self.stage, self.mode) {
            (Stage::Working, _) => return None,
            (Stage::Welcome, Mode::Install) if self.maintenance() => (
                Some(cancel()),
                primary_button(
                    "apply-choice",
                    match self.choice {
                        Choice::Update => s.choice_update,
                        Choice::Repair => s.choice_repair,
                        Choice::Uninstall => s.next,
                    },
                    (self.choice == Choice::Uninstall).then_some(IconName::ChevronRight),
                    colors,
                    cx.listener(|this, _, _, cx| this.apply_choice(cx)),
                )
                .into_any_element(),
            ),
            (Stage::Welcome, Mode::Install) => (
                Some(cancel()),
                primary_button(
                    "next",
                    s.next,
                    Some(IconName::ChevronRight),
                    colors,
                    cx.listener(|this, _, _, cx| this.go(Stage::Options, cx)),
                )
                .into_any_element(),
            ),
            (Stage::Options, Mode::Install) => (
                Some(
                    secondary_button(
                        "back",
                        s.back,
                        colors,
                        cx.listener(|this, _, _, cx| this.go(Stage::Welcome, cx)),
                    )
                    .into_any_element(),
                ),
                primary_button(
                    "install",
                    s.install,
                    None,
                    colors,
                    cx.listener(|this, _, _, cx| this.start(cx)),
                )
                .into_any_element(),
            ),
            (Stage::Welcome | Stage::Options, Mode::Uninstall) => (
                Some(cancel()),
                primary_button(
                    "uninstall",
                    s.uninstall,
                    None,
                    colors,
                    cx.listener(|this, _, _, cx| this.start(cx)),
                )
                .into_any_element(),
            ),
            (Stage::Done, _) => (
                None,
                primary_button(
                    "finish",
                    s.finish,
                    None,
                    colors,
                    cx.listener(|this, _, _, cx| this.finish(cx)),
                )
                .into_any_element(),
            ),
            (Stage::Failed(_), _) => (
                None,
                primary_button(
                    "close",
                    s.close,
                    None,
                    colors,
                    cx.listener(|this, _, _, cx| this.finish(cx)),
                )
                .into_any_element(),
            ),
        };

        Some(
            div()
                .flex_none()
                .h(px(68.))
                .px(px(28.))
                .flex()
                .items_center()
                .border_t_1()
                .border_color(colors.border)
                .child(div().children(left))
                .child(div().flex_1())
                .child(right)
                .into_any_element(),
        )
    }
}

fn cx_quit() -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    |_, _, cx| cx.quit()
}

fn heading(
    title: &'static str,
    body: impl Into<SharedString>,
    colors: Palette,
) -> impl IntoElement {
    let body: SharedString = body.into();
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .when(!body.is_empty(), |heading| {
            heading.child(
                div()
                    .text_size(px(13.5))
                    .line_height(px(20.))
                    .text_color(colors.text_secondary)
                    .child(body),
            )
        })
}

/// Círculo grande com um ícone, para a conclusão e para os erros.
fn badge(name: IconName, tone: Hsla) -> impl IntoElement {
    div()
        .size(px(60.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(tone.opacity(0.16))
        .child(icon(name, 28., tone))
}

fn progress_bar(fraction: f32, colors: Palette) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .child(
            div()
                .flex_1()
                .h(px(8.))
                .rounded_full()
                .overflow_hidden()
                .bg(colors.selected)
                .child(
                    div()
                        .h_full()
                        .w(relative(fraction.clamp(0., 1.)))
                        .rounded_full()
                        .bg(colors.accent),
                ),
        )
        .child(
            div()
                .w(px(40.))
                .text_color(colors.text_secondary)
                .child(format!("{}%", (fraction * 100.).round() as u32)),
        )
}
