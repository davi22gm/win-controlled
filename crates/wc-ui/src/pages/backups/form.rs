//! O cadastro de um backup. Os botões de cada grupo ficam na linha do título.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    PathPromptOptions, Stateful, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px,
};
use wc_core::{
    backups::{Problem, copies, measure},
    utilities::format_size,
};

use super::{
    BackupsPage,
    estimate::{Speed, format_duration},
};
use crate::{
    assets::IconName,
    components::{ButtonStyle, Tooltip, button, icon, switch},
    i18n::{Language, Strings},
    settings::Settings,
    theme::Palette,
};

/// Qual lista de caminhos uma escolha alimenta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Sources,
    Destinations,
}

impl BackupsPage {
    /// Abre o seletor do Windows e acrescenta o escolhido ao item atual.
    fn add_paths(&mut self, target: Target, folders: bool, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: !folders,
            directories: folders,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |page, cx| {
            let paths = match chosen.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Err(error)) => {
                    wc_core::log!("não foi possível escolher: {error}");
                    return;
                }
                // Cancelado ou descartado.
                _ => return,
            };
            // Falha apenas se a página já foi destruída.
            let _ = page.update(cx, |page, cx| {
                // O item pode ter sido cancelado com o seletor aberto.
                let Some(entry) = page.entry_mut(id) else {
                    return;
                };
                let list = match target {
                    Target::Sources => &mut entry.draft.sources,
                    Target::Destinations => &mut entry.draft.destinations,
                };
                for path in paths {
                    if !list.contains(&path) {
                        list.push(path);
                    }
                }
                if target == Target::Sources {
                    entry.draft.suggest_codenames();
                    page.sync_codenames(cx);
                }
                page.measure(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn remove_path(&mut self, target: Target, index: usize, cx: &mut Context<Self>) {
        self.edit(cx, |draft| {
            let list = match target {
                Target::Sources => &mut draft.sources,
                Target::Destinations => &mut draft.destinations,
            };
            if index < list.len() {
                let removed = list.remove(index);
                if target == Target::Sources {
                    draft.codenames.remove(&removed);
                }
            }
        });
        self.sync_codenames(cx);
        self.measure(cx);
    }

    /// Abre a pasta no Explorador de Arquivos. Um arquivo aparece selecionado na
    /// pasta dele, sem ser executado.
    fn open_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        if path.is_dir() {
            cx.open_with_system(path);
        } else if path.is_file() {
            cx.reveal_path(path);
        } else {
            let message = Settings::strings(cx).bk_open_missing.to_owned();
            self.show_toast(false, message, cx);
        }
    }

    fn render_paths(
        &self,
        target: Target,
        paths: &[PathBuf],
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let (id, open_id) = match target {
            Target::Sources => ("source", "open-source"),
            Target::Destinations => ("destination", "open-destination"),
        };
        // Só o que é copiado tem codinome.
        let draft = self
            .current()
            .map(|entry| entry.draft.clone())
            .filter(|_| target == Target::Sources);
        let rows = paths.iter().enumerate().map(|(index, path)| {
            let codename = draft
                .as_ref()
                .and_then(|draft| self.render_codename(draft, path, strings, colors));
            // O que não existe mais aparece como pasta.
            let kind = if path.is_file() {
                IconName::File
            } else {
                IconName::Folder
            };
            let chosen = path.clone();
            let open = row_button((open_id, index), IconName::Open, colors)
                .on_click(cx.listener(move |this, _, _, cx| this.open_path(&chosen, cx)));
            let row = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(32.))
                .pl(px(12.))
                .pr(px(4.))
                .rounded(px(8.))
                .bg(colors.surface)
                .child(icon(kind, 15., colors.text_secondary))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(path.display().to_string()),
                )
                .child(Tooltip::new(
                    (open_id, index),
                    strings.bk_open_location,
                    open,
                ))
                .child(
                    row_button((id, index), IconName::Close, colors).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.remove_path(target, index, cx);
                        },
                    )),
                );
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(row)
                .children(codename)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(rows)
            .when(paths.is_empty(), |list| {
                list.child(
                    div()
                        .text_color(colors.text_muted)
                        .child(strings.bk_nothing_added),
                )
            })
    }

    /// Só aparece depois que há o que copiar.
    fn render_estimate(
        &self,
        destinations: &[PathBuf],
        comma: bool,
        strings: &'static Strings,
        colors: Palette,
    ) -> Option<Div> {
        let scan = self.scan.as_ref()?;
        let card = card(strings.bk_estimate_title, None, None, colors);
        let Some(size) = scan.size else {
            return Some(card.child(strings.bk_estimate_calculating));
        };

        // Soma como se os destinos fossem copiados um após o outro.
        let mut total = (!destinations.is_empty()).then_some(Duration::ZERO);
        let rows: Vec<Div> = destinations
            .iter()
            .map(|destination| {
                let text = match self.speeds.get(destination) {
                    Some(&Speed::Known(speed)) => {
                        let time = measure::estimate(size, speed);
                        total = total.map(|total| total.saturating_add(time));
                        format!(
                            "{} ({}/s)",
                            format_duration(time, strings),
                            format_size(speed as u64, comma)
                        )
                    }
                    Some(Speed::Failed) => {
                        total = None;
                        strings.bk_estimate_failed.to_owned()
                    }
                    Some(Speed::Measuring) | None => {
                        total = None;
                        strings.bk_estimate_calculating.to_owned()
                    }
                };
                div()
                    .flex()
                    .gap(px(12.))
                    .text_color(colors.text_secondary)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(destination.display().to_string()),
                    )
                    .child(text)
            })
            .collect();

        let summary = format!(
            "{} · {} {}",
            format_size(size.bytes, comma),
            size.files,
            strings.bk_estimate_files
        );
        Some(
            card.child(
                div()
                    .text_size(px(16.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(summary),
            )
            .when(size.unreadable > 0, |card| {
                card.child(div().text_color(colors.warning).child(format!(
                    "{} {}",
                    size.unreadable, strings.bk_estimate_unreadable
                )))
            })
            .children(rows)
            .when_some(total, |card, total| {
                card.child(div().child(format!(
                    "{}: {}",
                    strings.bk_estimate_total,
                    format_duration(total, strings)
                )))
            })
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(colors.text_muted)
                    .child(strings.bk_estimate_note),
            ),
        )
    }

    fn render_schedule(
        &self,
        schedule: &str,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let presets = [
            ("*/15 * * * *", strings.bk_preset_15_minutes),
            ("0 * * * *", strings.bk_preset_hourly),
            ("0 */6 * * *", strings.bk_preset_6_hours),
            ("0 20 * * *", strings.bk_preset_daily),
            ("0 20 * * 0", strings.bk_preset_weekly),
            ("0 20 1 * *", strings.bk_preset_monthly),
        ];
        let chips = presets.map(|(expression, label)| {
            let active = schedule == expression;
            div()
                .id(expression)
                .h(px(30.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded_full()
                .border_1()
                .border_color(if active { colors.accent } else { colors.border })
                .when(active, |chip| chip.bg(colors.selected))
                .when(!active, |chip| chip.hover(|style| style.bg(colors.hover)))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(cx, |draft| draft.schedule = expression.into());
                    this.sync_fields(cx);
                }))
                .child(label)
        });

        let labels = [
            strings.bk_cron_minute,
            strings.bk_cron_hour,
            strings.bk_cron_day,
            strings.bk_cron_month,
            strings.bk_cron_weekday,
        ];
        let fields = self.cron.iter().zip(labels).map(|(field, label)| {
            div()
                .w(px(96.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(colors.text_muted)
                        .child(label),
                )
                .child(field.clone())
        });
        let info = Tooltip::new(
            "cron-help",
            strings.bk_cron_help,
            icon(IconName::Info, 15., colors.text_muted),
        );

        card(strings.bk_schedule_title, None, None, colors)
            .child(div().flex().flex_wrap().gap(px(6.)).children(chips))
            .child(
                div()
                    .pt(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(strings.bk_cron_title)
                    .child(info),
            )
            .child(div().flex().flex_wrap().gap(px(8.)).children(fields))
    }

    pub(super) fn render_form(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(draft) = self.current().map(|entry| entry.draft.clone()) else {
            return div();
        };
        let comma = Settings::language(cx) == Language::PortugueseBrazil;
        let sources = self.render_paths(Target::Sources, &draft.sources, strings, colors, cx);
        let destinations = self.render_paths(
            Target::Destinations,
            &draft.destinations,
            strings,
            colors,
            cx,
        );
        let add = |id: &'static str, label, target, folders| {
            button(
                id,
                label,
                ButtonStyle::Secondary,
                true,
                colors,
                cx.listener(move |this, _, _, cx| this.add_paths(target, folders, cx)),
            )
            .into_any_element()
        };
        let source_buttons = div()
            .flex()
            .gap(px(8.))
            .child(add(
                "add-source-folder",
                strings.bk_add_folder,
                Target::Sources,
                true,
            ))
            .child(add(
                "add-source-files",
                strings.bk_add_files,
                Target::Sources,
                false,
            ))
            .into_any_element();
        let destination_button = add(
            "add-destination",
            strings.bk_add_folder,
            Target::Destinations,
            true,
        );

        // Só um backup já criado pode ser ativado ou desativado.
        let active = self
            .current()
            .and_then(|entry| entry.saved.as_ref())
            .map(|saved| {
                let toggle = switch(
                    "backup-active",
                    saved.enabled,
                    true,
                    (self.flips > 0).then_some(self.flips),
                    colors,
                    cx.listener(|this, _, _, cx| this.toggle_enabled(cx)),
                );
                card(
                    strings.bk_backup_active,
                    Some(strings.bk_backup_active_body),
                    Some(toggle.into_any_element()),
                    colors,
                )
            });
        // Mostra onde as cópias vão parar em cada destino.
        let folders: Vec<Div> = if draft.name.trim().is_empty() {
            Vec::new()
        } else {
            draft
                .destinations
                .iter()
                .map(|destination| {
                    let folder = copies::folder(destination, &draft.name);
                    div()
                        .text_size(px(11.5))
                        .text_color(colors.text_muted)
                        .truncate()
                        .child(format!(
                            "{}: {}\\aaaa-mm-dd-hh-mm-ss",
                            strings.bk_backup_folder,
                            folder.display()
                        ))
                })
                .collect()
        };

        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .pr(px(14.))
            .children(active)
            .children(self.render_run(strings, colors, cx))
            .child(card(strings.bk_backup_name, None, None, colors).child(self.name.clone()))
            .child(
                card(
                    strings.bk_backup_sources,
                    None,
                    Some(source_buttons),
                    colors,
                )
                .child(sources),
            )
            .child(
                card(
                    strings.bk_backup_destinations,
                    Some(strings.bk_backup_destinations_body),
                    Some(destination_button),
                    colors,
                )
                .child(destinations)
                .children(folders),
            )
            .children(self.render_estimate(&draft.destinations, comma, strings, colors))
            .children(self.render_usage(strings, colors, cx))
            .child(self.render_schedule(&draft.schedule, strings, colors, cx))
    }

    /// Excluir à esquerda; o que falta, cancelar e salvar à direita.
    pub(super) fn render_actions(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(entry) = self.current() else {
            return div();
        };
        let (new, changed) = (entry.saved.is_none(), entry.changed());
        let problem = entry.draft.problem();
        let busy = self.busy(entry.id);
        let deleting = self.deleting.contains(&entry.id);
        let taken = self.name_taken(entry.id, &entry.draft.name);
        let message = if taken {
            Some(strings.bk_problem_name_taken)
        } else {
            problem.map(|problem| match problem {
                Problem::Name => strings.bk_problem_name,
                Problem::NameInvalid => strings.bk_problem_name_invalid,
                Problem::Sources => strings.bk_problem_sources,
                Problem::CodenameInvalid => strings.bk_problem_codename,
                Problem::CodenameRepeated => strings.bk_problem_codename_repeated,
                Problem::Destinations => strings.bk_problem_destinations,
                Problem::DestinationInsideSource => strings.bk_problem_inside,
                Problem::Schedule => strings.bk_problem_schedule,
            })
        };
        let delete = (!new).then(|| self.render_delete_button(!busy, strings, colors, cx));

        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .pr(px(14.))
            .children(delete)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(colors.warning)
                    .children(message),
            )
            .child(button(
                "backup-cancel",
                strings.bk_cancel,
                ButtonStyle::Secondary,
                changed,
                colors,
                cx.listener(|this, _, _, cx| this.cancel(cx)),
            ))
            .child(button(
                "backup-save",
                strings.bk_save,
                ButtonStyle::Primary,
                changed && problem.is_none() && !taken && !deleting,
                colors,
                cx.listener(|this, _, _, cx| this.save(cx)),
            ))
    }
}

/// Um botão pequeno de ícone na linha de um caminho.
fn row_button(id: (&'static str, usize), name: IconName, colors: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|style| style.bg(colors.hover))
        .child(icon(name, 13., colors.text_muted))
}

/// Um grupo do formulário: título e descrição à esquerda e, na mesma linha, a
/// ação à direita.
pub(super) fn card(
    title: &'static str,
    body: Option<&'static str>,
    action: Option<AnyElement>,
    colors: Palette,
) -> Div {
    let header = div()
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
                        .child(title),
                )
                .children(body.map(|body| {
                    div()
                        .text_size(px(12.5))
                        .text_color(colors.text_muted)
                        .child(body)
                })),
        )
        .children(action.map(|action| div().flex_none().child(action)));

    div()
        .px(px(18.))
        .py(px(14.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .rounded(px(12.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.raised)
        .child(header)
}
