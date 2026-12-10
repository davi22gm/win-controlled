//! A confirmação de exclusão. Apagar as cópias roda em segundo plano, sem
//! travar o resto da página.

use gpui::{
    AnyElement, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use wc_core::backups::copies;

use super::BackupsPage;
use crate::{
    assets::IconName,
    components::{ButtonStyle, button, icon, modal},
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

#[derive(Debug, Clone, Copy)]
pub(super) struct DeleteDialog {
    id: usize,
    /// Apagar também as cópias; sempre começa desmarcado.
    copies: bool,
}

impl BackupsPage {
    fn ask_delete(&mut self, cx: &mut Context<Self>) {
        self.dialog = self.selected.map(|id| DeleteDialog { id, copies: false });
        cx.notify();
    }

    /// O botão Excluir do rodapé.
    pub(super) fn render_delete_button(
        &self,
        enabled: bool,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        button(
            "backup-delete",
            strings.bk_delete,
            ButtonStyle::Secondary,
            enabled,
            colors,
            cx.listener(|this, _, _, cx| this.ask_delete(cx)),
        )
        .into_any_element()
    }

    pub fn close_dialog(&mut self, cx: &mut Context<Self>) {
        let delete = self.dialog.take().is_some();
        if self.rename_dialog.take().is_some() || delete {
            cx.notify();
        }
    }

    fn toggle_delete_copies(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.dialog {
            dialog.copies = !dialog.copies;
            cx.notify();
        }
    }

    fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        cx.notify();
        // Uma cópia pode ter começado no intervalo com a caixa aberta.
        if self.busy(dialog.id) {
            return;
        }
        // Valem o nome e os destinos gravados, não os que estão sendo editados.
        let Some(saved) = self.saved(dialog.id).filter(|_| dialog.copies) else {
            self.finish_delete(dialog.id, cx);
            return;
        };

        self.deleting.insert(dialog.id);
        let deleted_backup = saved.clone();
        let task =
            cx.background_spawn(async move { copies::delete(&saved.destinations, &saved.name) });
        cx.spawn(async move |page, cx| {
            let deleted = task.await;
            // Falha apenas se a página já foi destruída.
            let _ = page.update(cx, |page, cx| {
                page.deleting.remove(&dialog.id);
                match deleted {
                    Ok(()) => {
                        page.forget_usage(&deleted_backup);
                        page.finish_delete(dialog.id, cx);
                    }
                    Err(error) => {
                        wc_core::log!("não foi possível apagar as cópias: {error}");
                        let message = Settings::strings(cx).bk_delete_failed.to_owned();
                        page.show_toast(false, message, cx);
                    }
                }
            });
        })
        .detach();
    }

    /// Tira o cadastro do arquivo e da lista.
    fn finish_delete(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.write(id, None, cx) {
            self.remove(id, cx);
            let message = Settings::strings(cx).bk_toast_deleted.to_owned();
            self.show_toast(true, message, cx);
        }
    }

    pub(super) fn render_dialog(
        &self,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let dialog = self.dialog?;
        let checkbox = div()
            .id("delete-copies")
            .flex()
            .items_center()
            .gap(px(10.))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.toggle_delete_copies(cx)))
            .child(
                div()
                    .flex_none()
                    .size(px(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(5.))
                    .border_1()
                    .border_color(if dialog.copies {
                        colors.accent
                    } else {
                        colors.text_muted
                    })
                    .when(dialog.copies, |mark| {
                        mark.bg(colors.accent)
                            .child(icon(IconName::Check, 13., colors.on_accent))
                    }),
            )
            .child(strings.bk_delete_copies);

        let content = div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(strings.bk_delete_title),
            )
            .child(
                div()
                    .text_color(colors.text_secondary)
                    .child(strings.bk_delete_body),
            )
            .child(checkbox)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(button(
                        "delete-cancel",
                        strings.bk_cancel,
                        ButtonStyle::Secondary,
                        true,
                        colors,
                        cx.listener(|this, _, _, cx| this.close_dialog(cx)),
                    ))
                    .child(button(
                        "delete-confirm",
                        strings.bk_delete,
                        ButtonStyle::Danger,
                        true,
                        colors,
                        cx.listener(|this, _, _, cx| this.confirm_delete(cx)),
                    )),
            );

        let page = cx.weak_entity();
        Some(modal(window, colors, content, move |_, cx| {
            // A falha só ocorre se a página já foi destruída.
            let _ = page.update(cx, |page, cx| page.close_dialog(cx));
        }))
    }
}
