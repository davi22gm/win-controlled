//! Quanto o backup já ocupa em cada destino.

use std::{path::PathBuf, sync::atomic::AtomicBool};

use gpui::{
    AppContext as _, Context, Div, IntoElement as _, ParentElement as _, Styled as _, div, px,
};
use wc_core::{backups::copies, utilities::format_size};

use super::{BackupsPage, form::card};
use crate::{
    components::{ButtonStyle, button},
    i18n::{Language, Strings},
    settings::Settings,
    theme::Palette,
};

impl BackupsPage {
    /// Recalcula do zero, lendo as cópias de cada destino.
    fn refresh_usage(&mut self, cx: &mut Context<Self>) {
        let Some(saved) = self.current().and_then(|entry| entry.saved.clone()) else {
            return;
        };
        for destination in saved.destinations {
            let folder = copies::folder(&destination, &saved.name);
            if !self.recounting.insert(folder.clone()) {
                continue;
            }
            self.recount_failed.remove(&folder);
            let task = cx.background_spawn({
                let name = saved.name.clone();
                async move { copies::stored(&destination, &name, &AtomicBool::new(false)) }
            });
            cx.spawn(async move |page, cx| {
                let counted = task.await;
                // Falha apenas se a página já foi destruída.
                let _ = page.update(cx, |page, cx| {
                    page.recounting.remove(&folder);
                    match counted {
                        Ok(bytes) => page.usage.set(&folder, bytes),
                        Err(error) => {
                            wc_core::log!("não foi possível somar as cópias: {error}");
                            page.recount_failed.insert(folder);
                            let message = Settings::strings(cx).bk_toast_recount_failed.to_owned();
                            page.show_toast(false, message, cx);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    /// Só para um backup já criado, com os destinos gravados.
    pub(super) fn render_usage(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let comma = Settings::language(cx) == Language::PortugueseBrazil;
        let saved = self.current()?.saved.as_ref()?;
        let folders: Vec<(&PathBuf, PathBuf)> = saved
            .destinations
            .iter()
            .map(|destination| (destination, copies::folder(destination, &saved.name)))
            .collect();

        let rows = folders.iter().map(|(destination, folder)| {
            let known = self
                .usage
                .get(folder)
                .map(|bytes| format_size(bytes, comma));
            let text = if self.recounting.contains(folder) {
                strings.bk_estimate_calculating.to_owned()
            } else if self.recount_failed.contains(folder) {
                // O último total conhecido continua à vista.
                match known {
                    Some(known) => format!("{known} · {}", strings.bk_estimate_failed),
                    None => strings.bk_estimate_failed.to_owned(),
                }
            } else {
                known.unwrap_or_else(|| strings.bk_usage_unknown.to_owned())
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
        });

        let idle = folders
            .iter()
            .all(|(_, folder)| !self.recounting.contains(folder));
        let rows: Vec<Div> = rows.collect();
        let action = button(
            "usage-refresh",
            strings.bk_usage_refresh,
            ButtonStyle::Secondary,
            idle,
            colors,
            cx.listener(|this, _, _, cx| this.refresh_usage(cx)),
        );
        Some(
            card(
                strings.bk_usage_title,
                None,
                Some(action.into_any_element()),
                colors,
            )
            .children(rows),
        )
    }
}
