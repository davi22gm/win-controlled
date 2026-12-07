//! O modal de gerenciar perfis: usar, renomear, copiar, restaurar e excluir.

use gpui::{
    Context, Div, Focusable as _, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use wc_core::profile::{ControllerProfiles, MAX_PROFILES};

use super::{ControlsPage, config::profile_name};
use crate::{
    components::{ButtonStyle, button, modal},
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

/// O que um botão de uma linha faz.
type RowAction = Box<dyn Fn(&mut ControlsPage, &mut Window, &mut Context<ControlsPage>)>;

pub(super) struct Manage {
    /// O controle dos perfis.
    id: String,
    /// O perfil sendo renomeado.
    renaming: Option<usize>,
    /// O perfil cuja exclusão ou restauração espera confirmação.
    confirming: Option<(usize, Action)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Delete,
    Reset,
}

impl ControlsPage {
    pub(super) fn manage(&mut self, id: String, cx: &mut Context<Self>) {
        self.profile_menu = false;
        self.managing = Some(Manage {
            id,
            renaming: None,
            confirming: None,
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
        let id = manage.id.clone();
        self.change_profiles(&id, change, cx);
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
        let rows: Vec<Div> = (0..profiles.profiles.len())
            .map(|index| self.profile_row(manage, &profiles, index, strings, colors, cx))
            .collect();

        let create = button(
            "manage-new",
            strings.profile_new,
            ButtonStyle::Primary,
            !profiles.is_full(),
            colors,
            cx.listener(|this, _, _, cx| {
                let base = Settings::strings(cx).profile_base_name;
                this.managed(|all| all.create(base), cx);
            }),
        );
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
                            .child(strings.profile_manage),
                    )
                    .child(
                        div()
                            .text_color(colors.text_muted)
                            .child(format!("{}/{MAX_PROFILES}", profiles.profiles.len())),
                    ),
            )
            .children(rows)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .pt(px(6.))
                    .child(create)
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
    ) -> Div {
        let selected = profiles.selected == index;
        let name = profile_name(profiles, index, strings);
        let small = |id: &'static str, label, style, enabled| {
            move |on_click: RowAction, cx: &mut Context<Self>| {
                button(
                    (id, index),
                    label,
                    style,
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
            .gap(px(6.))
            .p(px(6.))
            .rounded(px(9.))
            .when(selected, |row| row.bg(colors.selected));

        if manage.renaming == Some(index) {
            let ok = small("rename-ok", strings.config_save, ButtonStyle::Primary, true)(
                Box::new(|this, _, cx| this.finish_rename(cx)),
                cx,
            );
            return row
                .child(div().flex_1().min_w_0().child(self.rename.clone()))
                .child(ok);
        }

        let row = row.child(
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
            let yes = small("confirm-yes", label, ButtonStyle::Danger, true)(
                Box::new(move |this, _, cx| {
                    this.managed(
                        |all| match action {
                            Action::Delete => all.remove(index),
                            Action::Reset => all.reset(index),
                        },
                        cx,
                    );
                }),
                cx,
            );
            let id = manage.id.clone();
            let no = small(
                "confirm-no",
                strings.config_cancel,
                ButtonStyle::Secondary,
                true,
            )(Box::new(move |this, _, cx| this.manage(id.clone(), cx)), cx);
            return row
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(colors.warning)
                        .child(question),
                )
                .child(yes)
                .child(no);
        }

        let removable = index > 0;
        let rename = small(
            "profile-rename",
            strings.profile_rename,
            ButtonStyle::Secondary,
            removable,
        )(
            Box::new(move |this, window, cx| this.start_rename(index, window, cx)),
            cx,
        );
        let copy_name = format!("{name} ({})", strings.profile_copy_suffix);
        let copy = small(
            "profile-copy",
            strings.profile_copy,
            ButtonStyle::Secondary,
            !profiles.is_full(),
        )(
            Box::new(move |this, _, cx| {
                this.managed(|all| all.duplicate(index, &copy_name), cx);
            }),
            cx,
        );
        let reset = small(
            "profile-reset",
            strings.profile_reset,
            ButtonStyle::Secondary,
            true,
        )(
            Box::new(move |this, _, cx| this.confirm(index, Action::Reset, cx)),
            cx,
        );
        let delete = small(
            "profile-delete",
            strings.profile_delete,
            ButtonStyle::Secondary,
            removable,
        )(
            Box::new(move |this, _, cx| this.confirm(index, Action::Delete, cx)),
            cx,
        );
        row.child(rename).child(copy).child(reset).child(delete)
    }
}
