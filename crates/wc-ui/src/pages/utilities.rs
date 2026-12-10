//! Página Utilidades: manutenção do Windows. Reinicia o áudio, redefine a rede
//! e limpa caches, mostrando quanto cada pasta ocupa. Uma busca filtra as
//! utilidades. Tudo o que demora roda fora da thread da interface.

use std::{sync::Arc, time::Duration};

use gpui::{
    Animation, AnimationExt as _, AppContext as _, Context, Div, Entity, HighlightStyle, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, StyledText, Subscription, Task, Window, div,
    ease_in_out, prelude::FluentBuilder as _, px,
};
use wc_core::utilities::{self, CacheFolder, CacheKind, CleanReport, SystemPass, Utilities};

use super::{
    scaffold,
    search::{matches, ranges},
};
use crate::{
    assets::IconName,
    components::{
        ButtonStyle, ScrollbarState, TextInput, TextInputEvent, button, icon, row_icon_button,
        scroll_area,
    },
    i18n::{Language, Strings},
    settings::Settings,
    theme::Palette,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Audio,
    Network,
    Cache,
    /// Uma única pasta do cache.
    Folder(CacheKind),
}

/// Tempo para o usuário achar o aviso e ler.
const TOAST: Duration = Duration::from_millis(8000);
const TOAST_FADE: Duration = Duration::from_millis(180);

/// Como terminou a última execução de uma utilidade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Done,
    Failed,
    Cleaned(CleanReport),
}

pub struct UtilitiesPage {
    utilities: Arc<dyn Utilities>,
    search: Entity<TextInput>,
    /// As pastas de cache; `None` até a primeira medição terminar.
    folders: Option<Vec<CacheFolder>>,
    /// As utilidades em andamento.
    busy: Vec<Tool>,
    /// O aviso do resultado, na tela por um tempo.
    toast: Option<(Tool, Outcome)>,
    toast_task: Option<Task<()>>,
    /// Muda a cada aviso, para a animação recomeçar.
    toasts: usize,
    /// A lista de pastas está aberta.
    details: bool,
    /// A redefinição da rede espera a confirmação.
    confirming: bool,
    scroll: ScrollbarState,
    scanning: Option<Task<()>>,
    running: Vec<(Tool, Task<()>)>,
    _search: Subscription,
}

impl UtilitiesPage {
    pub fn new(utilities: Arc<dyn Utilities>, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::new(|strings| strings.utilities_search, cx));
        let searching = cx.subscribe(&search, |_, _, _: &TextInputEvent, cx| cx.notify());
        Self {
            utilities,
            search,
            folders: None,
            busy: Vec::new(),
            toast: None,
            toast_task: None,
            toasts: 0,
            details: false,
            confirming: false,
            scroll: ScrollbarState::default(),
            scanning: None,
            running: Vec::new(),
            _search: searching,
        }
    }

    /// Ao entrar na página: mede o cache de novo.
    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.scan(cx);
    }

    /// `Esc` e a saída da página cancelam o que espera confirmação.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        if self.confirming {
            self.confirming = false;
            cx.notify();
        }
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        let utilities = Arc::clone(&self.utilities);
        self.scanning = Some(cx.spawn(async move |this, cx| {
            let folders = cx
                .background_spawn(async move { utilities.scan_cache() })
                .await;
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                this.folders = Some(folders);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn run(&mut self, tool: Tool, cx: &mut Context<Self>) {
        // Uma utilidade não impede as outras, só a si mesma.
        if self.busy.contains(&tool) {
            return;
        }
        self.busy.push(tool);
        if tool == Tool::Network {
            self.confirming = false;
        }
        self.toast = None;
        let utilities = Arc::clone(&self.utilities);
        let task = cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_spawn(async move {
                    let reset = |result: std::io::Result<()>, what: &str| match result {
                        Ok(()) => Outcome::Done,
                        Err(error) => {
                            wc_core::log!("não foi possível {what}: {error}");
                            Outcome::Failed
                        }
                    };
                    match tool {
                        Tool::Audio => reset(utilities.reset_audio(), "reiniciar o áudio"),
                        Tool::Network => reset(utilities.reset_network(), "redefinir a rede"),
                        Tool::Cache => Outcome::Cleaned(utilities.clean_cache(&CacheKind::ALL)),
                        Tool::Folder(kind) => Outcome::Cleaned(utilities.clean_cache(&[kind])),
                    }
                })
                .await;
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                this.busy.retain(|running| *running != tool);
                this.show_toast(tool, outcome, cx);
                if matches!(tool, Tool::Cache | Tool::Folder(_)) {
                    this.scan(cx);
                }
                cx.notify();
            });
        });
        // A anterior, já terminada, é solta aqui.
        self.running.retain(|(running, _)| *running != tool);
        self.running.push((tool, task));
        cx.notify();
    }

    fn ask_network(&mut self, cx: &mut Context<Self>) {
        self.confirming = true;
        cx.notify();
    }

    fn show_toast(&mut self, tool: Tool, outcome: Outcome, cx: &mut Context<Self>) {
        self.toast = Some((tool, outcome));
        self.toasts += 1;
        self.toast_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST).await;
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                this.toast = None;
                cx.notify();
            });
        }));
    }

    fn toggle_details(&mut self, cx: &mut Context<Self>) {
        self.details = !self.details;
        cx.notify();
    }

    /// O ícone, a cor e o texto do aviso de um resultado.
    fn message(
        tool: Tool,
        outcome: Outcome,
        strings: &'static Strings,
        comma: bool,
        colors: Palette,
    ) -> (IconName, Hsla, String) {
        let (ok, warning) = (
            (IconName::Check, colors.accent),
            (IconName::Close, colors.warning),
        );
        let ((name, color), text) = match (tool, outcome) {
            (Tool::Audio, Outcome::Done) => (ok, strings.util_audio_done.to_owned()),
            (Tool::Audio, _) => (warning, strings.util_audio_error.to_owned()),
            (Tool::Network, Outcome::Done) => (ok, strings.util_network_done.to_owned()),
            (Tool::Network, _) => (warning, strings.util_network_error.to_owned()),
            (Tool::Cache | Tool::Folder(_), Outcome::Cleaned(report)) => {
                let name = match tool {
                    Tool::Folder(kind) => format!("{}: ", folder_label(kind, strings)),
                    _ => String::new(),
                };
                let mut text = format!(
                    "{name}{} {}",
                    utilities::format_size(report.freed, comma),
                    strings.util_cache_freed
                );
                if report.skipped > 0 {
                    text += &format!(" · {} {}", report.skipped, strings.util_cache_skipped);
                }
                if report.system == SystemPass::Declined {
                    text += &format!(" · {}", strings.util_cache_declined);
                    (warning, text)
                } else {
                    (ok, text)
                }
            }
            (Tool::Cache | Tool::Folder(_), _) => (warning, String::new()),
        };
        (name, color, text)
    }

    fn render_audio(
        &self,
        strings: &'static Strings,
        query: &str,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let busy = self.busy.contains(&Tool::Audio);
        let action = button(
            "util-audio",
            if busy {
                strings.util_running
            } else {
                strings.util_audio_action
            },
            ButtonStyle::Primary,
            !busy,
            colors,
            cx.listener(|this, _, _, cx| this.run(Tool::Audio, cx)),
        );
        card(
            strings.util_audio_title,
            strings.util_audio_body,
            query,
            colors,
            action.into_any_element(),
            None,
        )
    }

    fn render_network(
        &self,
        strings: &'static Strings,
        query: &str,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let busy = self.busy.contains(&Tool::Network);
        let actions = if self.confirming {
            div()
                .flex()
                .flex_none()
                .gap(px(8.))
                .child(button(
                    "util-network-confirm",
                    strings.util_network_confirm,
                    ButtonStyle::Danger,
                    !busy,
                    colors,
                    cx.listener(|this, _, _, cx| this.run(Tool::Network, cx)),
                ))
                .child(button(
                    "util-network-cancel",
                    strings.config_cancel,
                    ButtonStyle::Secondary,
                    true,
                    colors,
                    cx.listener(|this, _, _, cx| this.dismiss(cx)),
                ))
                .into_any_element()
        } else {
            button(
                "util-network",
                if busy {
                    strings.util_running
                } else {
                    strings.util_network_action
                },
                ButtonStyle::Primary,
                !busy,
                colors,
                cx.listener(|this, _, _, cx| this.ask_network(cx)),
            )
            .into_any_element()
        };
        card(
            strings.util_network_title,
            strings.util_network_body,
            query,
            colors,
            actions,
            self.confirming.then_some(strings.util_network_warning),
        )
    }

    fn render_cache(
        &self,
        strings: &'static Strings,
        query: &str,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let comma = Settings::language(cx) == Language::PortugueseBrazil;
        let busy = self.busy.contains(&Tool::Cache);
        let action = button(
            "util-cache",
            if busy {
                strings.util_running
            } else {
                strings.util_cache_action
            },
            ButtonStyle::Primary,
            !busy,
            colors,
            cx.listener(|this, _, _, cx| this.run(Tool::Cache, cx)),
        );

        let total = match &self.folders {
            None => strings.util_cache_calculating.to_owned(),
            Some(folders) => {
                let bytes: u64 = folders.iter().map(|folder| folder.bytes).sum();
                let restricted = folders.iter().any(|folder| folder.restricted);
                size_text(bytes, restricted, comma)
            }
        };
        let summary = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(strings.util_cache_total),
            )
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(colors.accent)
                    .child(total),
            );

        let rows = self
            .folders
            .iter()
            .flatten()
            .enumerate()
            .map(|(at, folder)| {
                let paths = folder
                    .paths
                    .iter()
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("  ·  ");
                // Sem leitura nem o que medir: não há número a mostrar.
                let kind = folder.kind;
                let cleaning = busy || self.busy.contains(&Tool::Folder(kind));
                let has_content = folder.bytes > 0 || folder.restricted;
                let size = if self.busy.contains(&Tool::Folder(kind)) {
                    strings.util_running.to_owned()
                } else if folder.restricted && folder.bytes == 0 {
                    "—".to_owned()
                } else {
                    size_text(folder.bytes, folder.restricted, comma)
                };
                div()
                    .py(px(8.))
                    .when(at > 0, |row| row.border_t_1().border_color(colors.border))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().child(folder_label(folder.kind, strings)))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .text_color(colors.text_muted)
                                    .child(paths),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(colors.text_secondary)
                            .child(size),
                    )
                    .child(row_icon_button(
                        ("util-folder", at),
                        IconName::Trash,
                        strings.util_folder_clean,
                        has_content && !cleaning,
                        colors,
                        cx.listener(move |this, _, _, cx| this.run(Tool::Folder(kind), cx)),
                    ))
            });
        let table = div()
            .flex()
            .mt(px(2.))
            .flex_col()
            .px(px(12.))
            .rounded(px(10.))
            .border_1()
            .border_color(colors.border)
            .bg(colors.surface)
            .children(rows);

        let toggle = div()
            .id("util-details")
            .flex()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .text_size(px(12.5))
            .text_color(colors.text_secondary)
            .hover(|style| style.text_color(colors.text))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_details(cx)))
            .child(icon(
                if self.details {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                },
                14.,
                colors.text_secondary,
            ))
            .child(if self.details {
                strings.util_details_hide
            } else {
                strings.util_details_show
            });

        card(
            strings.util_cache_title,
            strings.util_cache_body,
            query,
            colors,
            action.into_any_element(),
            None,
        )
        .child(summary)
        .child(div().flex().child(toggle))
        .when(self.details, |card| card.child(table))
    }
}

impl Render for UtilitiesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Settings::palette(window.appearance(), cx);
        let strings = Settings::strings(cx);
        let query = self.search.read(cx).content().to_string();

        let folders: Vec<&'static str> = CacheKind::ALL
            .into_iter()
            .map(|kind| folder_label(kind, strings))
            .collect();
        let found = |texts: &[&str]| matches(&query, texts);
        let show_audio = found(&[
            strings.util_audio_title,
            strings.util_audio_body,
            strings.util_audio_keywords,
            strings.util_audio_action,
        ]);
        let show_network = found(&[
            strings.util_network_title,
            strings.util_network_body,
            strings.util_network_keywords,
            strings.util_network_action,
        ]);
        let mut cache_texts = vec![
            strings.util_cache_title,
            strings.util_cache_body,
            strings.util_cache_keywords,
            strings.util_cache_action,
        ];
        cache_texts.extend(folders);
        let show_cache = found(&cache_texts);

        let mut cards = div().flex().flex_col().gap(px(12.)).pr(px(10.));
        if show_audio {
            cards = cards.child(self.render_audio(strings, &query, colors, cx));
        }
        if show_network {
            cards = cards.child(self.render_network(strings, &query, colors, cx));
        }
        if show_cache {
            cards = cards.child(self.render_cache(strings, &query, colors, cx));
        }
        if !(show_audio || show_network || show_cache) {
            cards = cards.child(
                div()
                    .text_color(colors.text_muted)
                    .child(strings.utilities_no_results),
            );
        }

        let comma = Settings::language(cx) == Language::PortugueseBrazil;
        let toast = self.toast.map(|(tool, outcome)| {
            let (name, color, message) = Self::message(tool, outcome, strings, comma, colors);
            div()
                .absolute()
                .right(px(18.))
                .bottom(px(18.))
                .max_w(px(520.))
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
                    ("utilities-toast", self.toasts),
                    Animation::new(TOAST_FADE).with_easing(ease_in_out),
                    |toast, progress| toast.opacity(progress),
                )
        });

        let page = scaffold(
            strings.nav_utilities,
            strings.utilities_subtitle,
            colors,
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(div().max_w(px(420.)).child(self.search.clone()))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .child(scroll_area("utilities-scroll", &self.scroll, colors, cards)),
                ),
        );
        div().relative().size_full().child(page).children(toast)
    }
}

/// O cartão de uma utilidade: título e descrição à esquerda e a ação à direita,
/// na mesma linha. A que tem o que foi buscado ganha a cor de destaque na borda
/// e o trecho marcado. `warning` explica uma consequência antes de confirmar.
fn card(
    title: &'static str,
    body: &'static str,
    query: &str,
    colors: Palette,
    action: gpui::AnyElement,
    warning: Option<&'static str>,
) -> Div {
    let found = !query.trim().is_empty() && matches(query, &[title, body]);
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(18.))
        .py(px(14.))
        .rounded(px(12.))
        .border_1()
        .border_color(if found { colors.accent } else { colors.border })
        .bg(colors.raised)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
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
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(highlighted(title, query, colors)),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(colors.text_muted)
                                .child(highlighted(body, query, colors)),
                        )
                        .when_some(warning, |column, warning| {
                            column.child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(colors.warning)
                                    .child(warning),
                            )
                        }),
                )
                .child(div().flex_none().child(action)),
        )
}

fn folder_label(kind: CacheKind, strings: &'static Strings) -> &'static str {
    match kind {
        CacheKind::UserTemp => strings.util_dir_user_temp,
        CacheKind::WindowsTemp => strings.util_dir_windows_temp,
        CacheKind::Prefetch => strings.util_dir_prefetch,
        CacheKind::WindowsUpdate => strings.util_dir_updates,
        CacheKind::ErrorReports => strings.util_dir_reports,
        CacheKind::CrashDumps => strings.util_dir_dumps,
        CacheKind::Shaders => strings.util_dir_shaders,
        CacheKind::WebCache => strings.util_dir_web,
    }
}

/// O tamanho; com um "+" quando parte do conteúdo só um administrador lê.
fn size_text(bytes: u64, restricted: bool, comma: bool) -> String {
    let size = utilities::format_size(bytes, comma);
    if restricted { format!("{size}+") } else { size }
}

/// O texto com o que foi buscado marcado.
fn highlighted(text: &'static str, query: &str, colors: Palette) -> StyledText {
    let mark = HighlightStyle {
        background_color: Some(colors.accent.opacity(0.35)),
        ..HighlightStyle::default()
    };
    StyledText::new(text)
        .with_highlights(ranges(query, text).into_iter().map(|range| (range, mark)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restricted_size_is_a_lower_bound() {
        assert_eq!(size_text(1536, false, false), "1.5 KB");
        assert_eq!(size_text(1536, true, true), "1,5 KB+");
    }

    #[test]
    fn the_search_finds_utilities_by_their_keywords() {
        for language in [Language::English, Language::PortugueseBrazil] {
            let strings = language.strings();
            assert!(matches("dns", &[strings.util_network_keywords]));
            assert!(matches("prefetch", &[strings.util_dir_prefetch]));
            assert!(!matches("dns", &[strings.util_audio_keywords]));
        }
    }
}
