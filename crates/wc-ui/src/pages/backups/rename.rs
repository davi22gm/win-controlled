//! Quando salvar muda o nome de um item, pergunta se as cópias antigas
//! acompanham.

use gpui::{
    AppContext as _, Context, IntoElement, ParentElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use wc_core::backups::{
    Backup,
    copies::{self, Rename, Renamed},
};

use super::BackupsPage;
use crate::{
    components::{ButtonStyle, button, modal},
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

/// Um salvamento esperando a resposta.
pub(super) struct RenameDialog {
    id: usize,
    old: Backup,
    new: Backup,
    renames: Vec<Rename>,
    /// `None` enquanto as cópias são procuradas.
    found: Option<Renamed>,
    /// Distingue esta pergunta de uma anterior já fechada.
    request: usize,
}

impl BackupsPage {
    /// Procura as cópias antigas. Sem nenhuma a renomear, salva direto.
    pub(super) fn ask_rename(
        &mut self,
        id: usize,
        old: Backup,
        new: Backup,
        renames: Vec<Rename>,
        cx: &mut Context<Self>,
    ) {
        self.requests += 1;
        let request = self.requests;
        let task = cx.background_spawn({
            let (old, renames) = (old.clone(), renames.clone());
            async move { copies::affected(&old.destinations, &old.name, &renames) }
        });
        self.rename_dialog = Some(RenameDialog {
            id,
            old,
            new,
            renames,
            found: None,
            request,
        });
        cx.notify();
        cx.spawn(async move |page, cx| {
            let found = task.await;
            // Falha apenas se a página já foi destruída.
            let _ = page.update(cx, |page, cx| {
                let Some(dialog) = &mut page.rename_dialog else {
                    return;
                };
                if dialog.request != request {
                    return;
                }
                if found.copies == 0 && found.failed.is_empty() {
                    page.confirm_rename(false, cx);
                } else {
                    dialog.found = Some(found);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Salva e, se `rename`, leva os nomes novos para as cópias antigas.
    fn confirm_rename(&mut self, rename: bool, cx: &mut Context<Self>) {
        let Some(dialog) = self.rename_dialog.take() else {
            return;
        };
        cx.notify();
        if !self.commit(dialog.id, dialog.new, cx) || !rename {
            return;
        }
        let RenameDialog {
            id, old, renames, ..
        } = dialog;
        // Uma cópia nova na mesma pasta espera a renomeação terminar.
        let folder = old.name.to_lowercase();
        self.running.insert(folder.clone());
        self.renaming.insert(id);
        let task = cx.background_spawn(async move {
            copies::rename_items(&old.destinations, &old.name, &renames)
        });
        cx.spawn(async move |page, cx| {
            let result = task.await;
            // Falha apenas se a página já foi destruída.
            let _ = page.update(cx, |page, cx| {
                page.running.remove(&folder);
                page.renaming.remove(&id);
                let strings = Settings::strings(cx);
                let message = if result.failed.is_empty() {
                    format!("{} {}", strings.bk_toast_renamed, result.copies)
                } else {
                    let failed: Vec<String> = result
                        .failed
                        .iter()
                        .map(|destination| destination.display().to_string())
                        .collect();
                    format!("{} {}", strings.bk_toast_rename_failed, failed.join(", "))
                };
                page.show_toast(result.failed.is_empty(), message, cx);
                page.start_ready(cx);
            });
        })
        .detach();
    }

    pub(super) fn render_rename_dialog(
        &self,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let dialog = self.rename_dialog.as_ref()?;
        // Não se renomeia no meio de uma cópia.
        let busy = self.busy(dialog.id) || self.running.contains(&dialog.old.name.to_lowercase());
        let names = dialog.renames.iter().map(|rename| {
            div().child(format!(
                "{} → {}",
                rename.from.to_string_lossy(),
                rename.to.to_string_lossy()
            ))
        });
        let found = dialog.found.as_ref();
        let summary = found.map_or_else(
            || strings.bk_rename_checking.to_owned(),
            |found| format!("{} {}", strings.bk_rename_count, found.copies),
        );
        let unreachable = found.filter(|found| !found.failed.is_empty()).map(|found| {
            div()
                .flex()
                .flex_col()
                .text_color(colors.warning)
                .child(strings.bk_rename_unreachable)
                .children(
                    found
                        .failed
                        .iter()
                        .map(|destination| div().child(destination.display().to_string())),
                )
        });
        let can_rename = !busy && found.is_some_and(|found| found.copies > 0);

        let content = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(strings.bk_rename_title),
            )
            .child(
                div()
                    .text_color(colors.text_secondary)
                    .child(strings.bk_rename_body),
            )
            .child(div().flex().flex_col().gap(px(2.)).children(names))
            .child(div().text_color(colors.text_secondary).child(summary))
            .children(unreachable)
            .when(busy, |content| {
                content.child(
                    div()
                        .text_color(colors.warning)
                        .child(strings.bk_rename_busy),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(button(
                        "rename-cancel",
                        strings.bk_cancel,
                        ButtonStyle::Secondary,
                        true,
                        colors,
                        cx.listener(|this, _, _, cx| this.close_dialog(cx)),
                    ))
                    .child(button(
                        "rename-keep",
                        strings.bk_rename_keep,
                        ButtonStyle::Secondary,
                        found.is_some(),
                        colors,
                        cx.listener(|this, _, _, cx| this.confirm_rename(false, cx)),
                    ))
                    .child(button(
                        "rename-confirm",
                        strings.bk_rename_confirm,
                        ButtonStyle::Primary,
                        can_rename,
                        colors,
                        cx.listener(|this, _, _, cx| this.confirm_rename(true, cx)),
                    )),
            );

        let page = cx.weak_entity();
        Some(modal(window, colors, content, move |_, cx| {
            // A falha só ocorre se a página já foi destruída.
            let _ = page.update(cx, |page, cx| page.close_dialog(cx));
        }))
    }
}
