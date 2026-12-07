//! Levar perfis para fora e para dentro: arquivo e outros controles.

use gpui::{
    Context, Div, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, px,
};
use wc_core::{
    Controller, backup,
    profile::{Imported, Profile},
};

use super::{ControlsPage, config::profile_name};
use crate::{files, i18n::Strings, settings::Settings, theme::Palette};

/// O que dizer no modal depois de uma transferência.
pub(super) struct Notice {
    pub text: String,
    pub failed: bool,
}

/// Os perfis de `id` a transferir, todos ou só o `index`, com o padrão já
/// chamado pelo nome mostrado.
fn outgoing(id: &str, index: Option<usize>, cx: &Context<ControlsPage>) -> Vec<Profile> {
    let strings = Settings::strings(cx);
    let all = Settings::profiles(id, cx);
    all.profiles
        .iter()
        .enumerate()
        .filter(|(at, _)| index.is_none_or(|index| index == *at))
        // Levando todos, um padrão intocado não tem o que acrescentar.
        .filter(|(_, profile)| {
            index.is_some() || !profile.is_default() || profile.config != Default::default()
        })
        .map(|(at, profile)| Profile {
            name: if profile.is_default() {
                format!(
                    "{} ({})",
                    strings.profile_default, strings.profile_copy_suffix
                )
            } else {
                profile_name(&all, at, strings)
            },
            config: profile.config,
        })
        .collect()
}

fn summary(imported: Imported, strings: &Strings) -> Notice {
    let mut text = format!("{}: {}", strings.transfer_added, imported.added);
    if imported.left_out > 0 {
        text += &format!(" · {}: {}", strings.transfer_left_out, imported.left_out);
    }
    Notice {
        text,
        failed: imported.left_out > 0,
    }
}

impl ControlsPage {
    pub(super) fn export_profiles(&mut self, id: &str, cx: &mut Context<Self>) {
        let text = backup::encode_profiles(&Settings::profiles(id, cx));
        let saving = files::save("win-controlled-perfis.toml".into(), text, cx);
        cx.spawn(async move |this, cx| {
            let Some(result) = saving.await else { return };
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                let strings = Settings::strings(cx);
                let notice = match result {
                    Ok(()) => Notice {
                        text: strings.transfer_exported.into(),
                        failed: false,
                    },
                    Err(error) => {
                        wc_core::log!("não foi possível exportar os perfis: {error}");
                        Notice {
                            text: strings.transfer_export_error.into(),
                            failed: true,
                        }
                    }
                };
                this.notice(notice, cx);
            });
        })
        .detach();
    }

    /// Acrescenta os perfis de um arquivo, sem apagar os que existem.
    pub(super) fn import_profiles(&mut self, id: String, cx: &mut Context<Self>) {
        let opening = files::open(cx);
        cx.spawn(async move |this, cx| {
            let Some(result) = opening.await else { return };
            let result = result.and_then(|text| backup::decode_profiles(&text));
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                let strings = Settings::strings(cx);
                let notice = match result {
                    Ok(mut incoming) => {
                        // O padrão do arquivo vira um perfil comum.
                        if let Some(default) =
                            incoming.iter_mut().find(|profile| profile.is_default())
                            && default.config != Default::default()
                        {
                            default.name = format!(
                                "{} ({})",
                                strings.profile_default, strings.transfer_imported
                            );
                        }
                        let mut all = Settings::profiles(&id, cx);
                        let imported = all.import(&incoming);
                        Settings::set_profiles(all, cx);
                        summary(imported, strings)
                    }
                    Err(error) => {
                        wc_core::log!("não foi possível importar os perfis: {error}");
                        Notice {
                            text: strings.transfer_import_error.into(),
                            failed: true,
                        }
                    }
                };
                this.notice(notice, cx);
            });
        })
        .detach();
    }

    /// Copia perfis de `from` para o controle `to`.
    pub(super) fn send_profiles(
        &mut self,
        from: &str,
        index: Option<usize>,
        to: &str,
        cx: &mut Context<Self>,
    ) {
        let incoming = outgoing(from, index, cx);
        let mut all = Settings::profiles(to, cx);
        let imported = all.import(&incoming);
        Settings::set_profiles(all, cx);
        let notice = summary(imported, Settings::strings(cx));
        self.notice(notice, cx);
    }

    /// Os outros controles da lista, para escolher o destino da cópia.
    pub(super) fn targets(
        &self,
        from: &str,
        index: Option<usize>,
        colors: Palette,
        strings: &'static Strings,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let others: Vec<&Controller> = self
            .controllers
            .iter()
            .filter(|controller| controller.id != from)
            .collect();
        if others.is_empty() {
            return vec![
                div()
                    .text_color(colors.text_muted)
                    .child(strings.transfer_no_targets),
            ];
        }
        others
            .into_iter()
            .enumerate()
            .map(|(at, controller)| {
                let (from, to) = (from.to_string(), controller.id.clone());
                div().child(
                    div()
                        .id(("transfer-target", at))
                        .p(px(8.))
                        .rounded(px(9.))
                        .border_1()
                        .border_color(colors.border)
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.send_profiles(&from, index, &to, cx);
                        }))
                        .child(controller.name.clone())
                        // Controles iguais só se distinguem pelo identificador.
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(colors.text_muted)
                                .child(controller.id.clone()),
                        ),
                )
            })
            .collect()
    }
}
