//! O modal de gerenciar perfis: usar, renomear, copiar, restaurar e excluir.

use gpui::{
    AnyElement, AppContext as _, Context, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};
use wc_core::profile::{ControllerProfiles, MAX_PROFILES};

use super::{
    super::search::matches,
    ControlsPage,
    config::{number_chip, profile_name},
    transfer::Notice,
};
use crate::{
    assets::IconName,
    components::{ButtonStyle, button, icon, icon_button, modal, row_icon_button},
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

/// O perfil sendo arrastado para outra posição; é também o que segue o
/// ponteiro.
#[derive(Clone)]
struct Dragged {
    index: usize,
    name: String,
}

impl Render for Dragged {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Settings::palette(window.appearance(), cx);
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(10.))
            .py(px(6.))
            .rounded(px(9.))
            .border_1()
            .border_color(colors.accent)
            .bg(colors.raised)
            .shadow_lg()
            .text_size(px(13.))
            .text_color(colors.text)
            .child(number_chip(self.index, colors))
            .child(self.name.clone())
    }
}

/// O que um botão de uma linha faz.
type RowAction = Box<dyn Fn(&mut ControlsPage, &mut Window, &mut Context<ControlsPage>)>;

pub(super) struct Manage {
    /// O controle dos perfis.
    id: String,
    /// O perfil sendo renomeado.
    renaming: Option<usize>,
    /// O perfil cuja exclusão ou restauração espera confirmação.
    confirming: Option<(usize, Action)>,
    /// Escolhendo para qual controle copiar: um perfil ou, sem índice, todos.
    sending: Option<Option<usize>>,
    /// O resultado da última transferência.
    notice: Option<Notice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Delete,
    Reset,
}

impl ControlsPage {
    pub(super) fn manage(&mut self, id: String, cx: &mut Context<Self>) {
        self.profile_menu = false;
        self.profile_search
            .update(cx, |search, cx| search.clear(cx));
        self.managing = Some(Manage {
            id,
            renaming: None,
            confirming: None,
            sending: None,
            notice: None,
        });
        cx.notify();
    }

    pub(super) fn close_manage(&mut self, cx: &mut Context<Self>) {
        if self.managing.take().is_some() {
            cx.notify();
        }
    }

    /// Uma mudança feita pelo modal, que encerra o que estava em andamento.
    fn managed(&mut self, change: impl FnOnce(&mut ControllerProfiles), cx: &mut Context<Self>) {
        let Some(manage) = &mut self.managing else {
            return;
        };
        manage.renaming = None;
        manage.confirming = None;
        manage.notice = None;
        let id = manage.id.clone();
        self.change_profiles(&id, change, cx);
    }

    /// Mostra o resultado de uma transferência e volta à lista.
    pub(super) fn notice(&mut self, notice: Notice, cx: &mut Context<Self>) {
        if let Some(manage) = &mut self.managing {
            manage.sending = None;
            manage.notice = Some(notice);
        }
        cx.notify();
    }

    fn choose_target(&mut self, sending: Option<Option<usize>>, cx: &mut Context<Self>) {
        if let Some(manage) = &mut self.managing {
            manage.renaming = None;
            manage.confirming = None;
            manage.notice = None;
            manage.sending = sending;
            cx.notify();
        }
    }

    fn start_rename(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(manage) = &mut self.managing else {
            return;
        };
        manage.renaming = Some(index);
        manage.confirming = None;
        let name = Settings::profiles(&manage.id, cx)
            .profiles
            .get(index)
            .map(|profile| profile.name.clone())
            .unwrap_or_default();
        self.rename
            .update(cx, |input, cx| input.set_content(name, cx));
        window.focus(&self.rename.focus_handle(cx), cx);
        cx.notify();
    }

    /// Confirma o nome digitado; em branco, o campo continua aberto.
    pub(super) fn finish_rename(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.managing.as_ref().and_then(|manage| manage.renaming) else {
            return;
        };
        let name = self.rename.read(cx).content().to_string();
        if !name.trim().is_empty() {
            self.managed(
                |all| {
                    all.rename(index, &name);
                },
                cx,
            );
        }
    }

    fn confirm(&mut self, index: usize, action: Action, cx: &mut Context<Self>) {
        if let Some(manage) = &mut self.managing {
            manage.renaming = None;
            manage.confirming = Some((index, action));
            cx.notify();
        }
    }

    pub(super) fn render_manage(
        &self,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let manage = self.managing.as_ref()?;
        let profiles = Settings::profiles(&manage.id, cx);
        let query = self.profile_search.read(cx).content().to_string();
        let rows: Vec<AnyElement> = match manage.sending {
            Some(index) => self
                .targets(&manage.id, index, colors, strings, cx)
                .into_iter()
                .map(IntoElement::into_any_element)
                .collect(),
            None => (0..profiles.profiles.len())
                .filter(|&index| matches(&query, &[&profile_name(&profiles, index, strings)]))
                .map(|index| self.profile_row(manage, &profiles, index, strings, colors, cx))
                .collect(),
        };
        // Só a busca deixa a lista de perfis vazia: sempre há o padrão.
        let empty = rows.is_empty().then(|| {
            let clear = button(
                "manage-clear-search",
                strings.profile_clear_search,
                ButtonStyle::Secondary,
                true,
                colors,
                cx.listener(|this, _, _, cx| {
                    this.profile_search
                        .update(cx, |search, cx| search.clear(cx));
                    cx.notify();
                }),
            );
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .py(px(28.))
                .px(px(16.))
                .rounded(px(11.))
                .border_1()
                .border_dashed()
                .border_color(colors.border)
                .child(
                    div()
                        .size(px(44.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(colors.selected)
                        .child(icon(IconName::Search, 20., colors.text_muted)),
                )
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(strings.profile_no_results),
                )
                .child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(colors.text_muted)
                        .child(format!("“{}”", query.trim())),
                )
                .child(div().pt(px(4.)).child(clear))
        });
        let title = match manage.sending {
            Some(Some(index)) => format!(
                "{}: {}",
                strings.transfer_send_one,
                profile_name(&profiles, index, strings)
            ),
            Some(None) => strings.transfer_send_all.to_string(),
            None => strings.profile_manage.to_string(),
        };
        let sending = manage.sending.is_some();
        let id = manage.id.clone();
        let export = icon_button(
            "manage-export",
            IconName::Upload,
            strings.transfer_export,
            true,
            colors,
            cx.listener(move |this, _, _, cx| this.export_profiles(&id, cx)),
        );
        let id = manage.id.clone();
        let import = icon_button(
            "manage-import",
            IconName::Download,
            strings.transfer_import,
            !profiles.is_full(),
            colors,
            cx.listener(move |this, _, _, cx| this.import_profiles(id.clone(), cx)),
        );
        let send_all = icon_button(
            "manage-send-all",
            IconName::Send,
            strings.transfer_send_all,
            true,
            colors,
            cx.listener(|this, _, _, cx| this.choose_target(Some(None), cx)),
        );
        let back = button(
            "manage-back",
            strings.config_cancel,
            ButtonStyle::Secondary,
            true,
            colors,
            cx.listener(|this, _, _, cx| this.choose_target(None, cx)),
        );
        let notice = manage.notice.as_ref().map(|notice| {
            div()
                .text_size(px(12.))
                .text_color(if notice.failed {
                    colors.warning
                } else {
                    colors.text_secondary
                })
                .child(notice.text.clone())
        });

        let create = icon_button(
            "manage-new",
            IconName::Plus,
            strings.profile_new,
            !profiles.is_full(),
            colors,
            cx.listener(|this, _, _, cx| {
                let base = Settings::strings(cx).profile_base_name;
                this.managed(|all| all.create(base), cx);
            }),
        );
        let toolbar = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().min_w_0().child(self.profile_search.clone()))
            .child(create)
            .child(import)
            .child(export)
            .child(send_all);
        // Com dez perfis numa janela baixa, só a lista rola.
        let list_height = (window.viewport_size().height - px(260.)).max(px(120.));
        let close = button(
            "manage-close",
            strings.profile_close,
            ButtonStyle::Secondary,
            true,
            colors,
            cx.listener(|this, _, _, cx| this.close_manage(cx)),
        );
        let content = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_color(colors.text_muted)
                            .child(format!("{}/{MAX_PROFILES}", profiles.profiles.len())),
                    ),
            )
            .when(!sending, |content| content.child(toolbar))
            .children(notice)
            .when(!rows.is_empty(), |content| {
                let rows = rows.into_iter().enumerate().map(|(at, row)| {
                    div()
                        .flex_none()
                        .py(px(3.))
                        .when(at > 0, |line| line.border_t_1().border_color(colors.border))
                        .child(row)
                });
                content.child(
                    div()
                        .id("manage-list")
                        .max_h(list_height)
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .px(px(4.))
                        .rounded(px(11.))
                        .border_1()
                        .border_color(colors.border)
                        .bg(colors.surface)
                        .children(rows),
                )
            })
            .children(empty)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .when(sending, |footer| footer.child(back))
                    .child(close),
            );

        let page = cx.weak_entity();
        Some(modal(window, colors, content, move |_, cx| {
            // A falha só ocorre se a página já foi destruída.
            let _ = page.update(cx, |page, cx| page.close_manage(cx));
        }))
    }

    /// Um perfil no modal. Um clique no nome passa a usá-lo.
    fn profile_row(
        &self,
        manage: &Manage,
        profiles: &ControllerProfiles,
        index: usize,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = profiles.selected == index;
        let name = profile_name(profiles, index, strings);
        let small = |id: &'static str, name, tooltip, enabled| {
            move |on_click: RowAction, cx: &mut Context<Self>| {
                row_icon_button(
                    (id, index),
                    name,
                    tooltip,
                    enabled,
                    colors,
                    cx.listener(move |this, _, window, cx| on_click(this, window, cx)),
                )
                .into_any_element()
            }
        };
        let row = div()
            .flex()
            .items_center()
            .relative()
            .gap(px(4.))
            .h(px(44.))
            .pl(px(10.))
            .pr(px(4.))
            .rounded(px(7.))
            .when(selected, |row| {
                // A barra marca o perfil em uso, mesmo sob o ponteiro.
                row.bg(colors.selected).child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(12.))
                        .w(px(3.))
                        .h(px(20.))
                        .rounded(px(2.))
                        .bg(colors.accent),
                )
            })
            .when(!selected, |row| row.hover(|style| style.bg(colors.hover)));

        if manage.renaming == Some(index) {
            let ok = small("rename-ok", IconName::Check, strings.profile_rename, true)(
                Box::new(|this, _, cx| this.finish_rename(cx)),
                cx,
            );
            return row
                .child(number_chip(index, colors))
                .child(div().flex_1().min_w_0().child(self.rename.clone()))
                .child(ok)
                .into_any_element();
        }

        // Arraste a linha sobre outra para trocar a posição.
        let dragged = Dragged {
            index,
            name: name.clone(),
        };
        let row = row
            .id(("profile-row", index))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .drag_over::<Dragged>(move |style, _, _, _| style.bg(colors.hover))
            .on_drop(cx.listener(move |this, dragged: &Dragged, _, cx| {
                let from = dragged.index;
                this.managed(|all| all.reorder(from, index), cx);
            }));

        let grip = icon(IconName::Grip, 14., colors.text_muted).flex_none();
        let row = row.child(grip).child(number_chip(index, colors)).child(
            div()
                .id(("profile-use", index))
                .flex_1()
                .min_w_0()
                .truncate()
                .px(px(4.))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.managed(|all| all.select(index), cx);
                }))
                .child(name.clone()),
        );

        if let Some((_, action)) = manage.confirming.filter(|(at, _)| *at == index) {
            let (question, label) = match action {
                Action::Delete => (strings.profile_delete_question, strings.profile_delete),
                Action::Reset => (strings.profile_reset_question, strings.profile_reset),
            };
            let yes = button(
                ("confirm-yes", index),
                label,
                ButtonStyle::Danger,
                true,
                colors,
                cx.listener(move |this, _, _, cx| {
                    this.managed(
                        |all| match action {
                            Action::Delete => all.remove(index),
                            Action::Reset => all.reset(index),
                        },
                        cx,
                    );
                }),
            );
            let no = button(
                ("confirm-no", index),
                strings.config_cancel,
                ButtonStyle::Secondary,
                true,
                colors,
                cx.listener(|this, _, _, cx| this.choose_target(None, cx)),
            );
            return row
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(colors.warning)
                        .child(question),
                )
                .child(yes)
                .child(no)
                .into_any_element();
        }

        let removable = !profiles.profiles[index].is_default();
        let rename = small(
            "profile-rename",
            IconName::Pencil,
            strings.profile_rename,
            removable,
        )(
            Box::new(move |this, window, cx| this.start_rename(index, window, cx)),
            cx,
        );
        let copy_name = format!("{name} ({})", strings.profile_copy_suffix);
        let copy = small(
            "profile-copy",
            IconName::Copy,
            strings.profile_copy,
            !profiles.is_full(),
        )(
            Box::new(move |this, _, cx| {
                this.managed(|all| all.duplicate(index, &copy_name), cx);
            }),
            cx,
        );
        let reset = small(
            "profile-reset",
            IconName::Reset,
            strings.profile_reset,
            true,
        )(
            Box::new(move |this, _, cx| this.confirm(index, Action::Reset, cx)),
            cx,
        );
        let delete = small(
            "profile-delete",
            IconName::Trash,
            strings.profile_delete,
            removable,
        )(
            Box::new(move |this, _, cx| this.confirm(index, Action::Delete, cx)),
            cx,
        );
        let send = small("profile-send", IconName::Send, strings.transfer_send, true)(
            Box::new(move |this, _, cx| this.choose_target(Some(Some(index)), cx)),
            cx,
        );
        row.child(rename)
            .child(copy)
            .child(send)
            .child(reset)
            .child(delete)
            .into_any_element()
    }
}
