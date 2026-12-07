//! A configuração do controle escolhido: o perfil, as faixas e o salvamento.

use gpui::{
    Context, Div, ParentElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};
use wc_core::{
    Controller,
    profile::{Config, ControllerProfiles, Part},
};

use super::ControlsPage;
use crate::{
    components::{ButtonStyle, button, menu, menu_item, popover, select, slider},
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

const SELECT_WIDTH: f32 = 230.;

/// O nome mostrado: o padrão não tem nome guardado.
pub fn profile_name(profiles: &ControllerProfiles, index: usize, strings: &Strings) -> String {
    match profiles.profiles.get(index) {
        Some(profile) if index > 0 => profile.name.clone(),
        _ => strings.profile_default.to_string(),
    }
}

impl ControlsPage {
    /// O que vale agora: o que está sendo editado ou o perfil em uso.
    pub(super) fn config(&self, id: &str, cx: &Context<Self>) -> Config {
        self.drafts
            .get(id)
            .copied()
            .unwrap_or_else(|| Settings::profiles(id, cx).current().config)
    }

    /// Muda os perfis de um controle e os grava.
    pub(super) fn change_profiles(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut ControllerProfiles),
        cx: &mut Context<Self>,
    ) {
        let mut profiles = Settings::profiles(id, cx);
        change(&mut profiles);
        Settings::set_profiles(profiles, cx);
        self.profile_menu = false;
        cx.notify();
    }

    fn set_value(&mut self, id: &str, part: Part, upper: bool, value: u8, cx: &mut Context<Self>) {
        let mut config = self.config(id, cx);
        let range = config.range(part);
        config.set(
            part,
            if upper {
                range.with_max(value)
            } else {
                range.with_min(value)
            },
        );
        // De volta ao que está salvo, não há mais o que salvar.
        if config == Settings::profiles(id, cx).current().config {
            self.drafts.remove(id);
        } else {
            self.drafts.insert(id.to_string(), config);
        }
        self.dragging = Some((part, upper));
        cx.notify();
    }

    fn save(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(config) = self.drafts.remove(id) {
            self.change_profiles(
                id,
                |all| {
                    let selected = all.selected;
                    if let Some(profile) = all.profiles.get_mut(selected) {
                        profile.config = config;
                    }
                },
                cx,
            );
        }
    }

    fn cancel(&mut self, id: &str, cx: &mut Context<Self>) {
        self.drafts.remove(id);
        cx.notify();
    }

    pub(super) fn render_config(
        &self,
        controller: &Controller,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = controller.id.as_str();
        let profiles = Settings::profiles(id, cx);
        let config = self.config(id, cx);
        let edited = self.drafts.contains_key(id);

        let rows = Part::ALL.map(|part| {
            let name = match part {
                Part::LeftStick => strings.test_left_stick,
                Part::RightStick => strings.test_right_stick,
                Part::LeftTrigger => strings.config_left_trigger,
                Part::RightTrigger => strings.config_right_trigger,
            };
            let (low, high) = match part {
                Part::LeftStick | Part::RightStick => {
                    (strings.config_dead_zone, strings.config_reach)
                }
                Part::LeftTrigger | Part::RightTrigger => (strings.config_min, strings.config_max),
            };
            let range = config.range(part);
            let low = self.range_row(id, part, false, low, range.min, colors, cx);
            let high = self.range_row(id, part, true, high, range.max, colors, cx);
            div()
                .flex()
                .flex_col()
                .child(div().text_size(px(12.5)).child(name))
                .child(low)
                .child(high)
        });

        let target = id.to_string();
        let save = button(
            "config-save",
            strings.config_save,
            ButtonStyle::Primary,
            edited,
            colors,
            cx.listener(move |this, _, _, cx| this.save(&target, cx)),
        );
        let target = id.to_string();
        let cancel = button(
            "config-cancel",
            strings.config_cancel,
            ButtonStyle::Secondary,
            edited,
            colors,
            cx.listener(move |this, _, _, cx| this.cancel(&target, cx)),
        );

        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .max_w(px(460.))
            .child(self.profile_bar(&profiles, edited, strings, colors, window, cx))
            .children(rows)
            .child(div().flex().gap(px(8.)).child(save).child(cancel))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(colors.warning)
                    .child(strings.config_preview_only),
            )
    }

    /// A caixa de perfis e o botão de gerenciar. Com alterações por salvar, a
    /// troca fica travada para nada se perder.
    fn profile_bar(
        &self,
        profiles: &ControllerProfiles,
        edited: bool,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = profiles.controller.clone();
        let trigger = select(
            "profile-select",
            profile_name(profiles, profiles.selected, strings).into(),
            self.profile_menu,
            colors,
            cx.listener(move |this, _, _, cx| {
                this.profile_menu = !edited && !this.profile_menu;
                cx.notify();
            }),
        );
        let list = self.profile_menu.then(|| {
            let items = (0..profiles.profiles.len()).map(|index| {
                let id = id.clone();
                menu_item(
                    ("profile", index),
                    None,
                    profile_name(profiles, index, strings),
                    index == profiles.selected,
                    colors,
                    cx.listener(move |this, _, _, cx| {
                        this.change_profiles(&id, |all| all.select(index), cx);
                    }),
                )
            });
            let target = id.clone();
            let create = (!profiles.is_full()).then(|| {
                menu_item(
                    "profile-new",
                    None,
                    strings.profile_new,
                    false,
                    colors,
                    cx.listener(move |this, _, _, cx| {
                        this.change_profiles(
                            &target,
                            |all| all.create(strings.profile_base_name),
                            cx,
                        );
                    }),
                )
            });
            let content = menu(strings.profile_title, colors)
                .w(px(SELECT_WIDTH))
                .children(items)
                .children(create);
            let page = cx.weak_entity();
            popover(window, content, move |_, cx| {
                // A falha só ocorre se a página já foi destruída.
                let _ = page.update(cx, |page, cx| {
                    page.profile_menu = false;
                    cx.notify();
                });
            })
        });
        let target = id.clone();
        let manage = button(
            "profile-manage",
            strings.profile_manage,
            ButtonStyle::Secondary,
            !edited,
            colors,
            cx.listener(move |this, _, _, cx| this.manage(target.clone(), cx)),
        );

        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .relative()
                            .w(px(SELECT_WIDTH))
                            .child(trigger)
                            .children(list),
                    )
                    .child(manage),
            )
            .when(edited, |bar| {
                bar.child(
                    div()
                        .text_size(px(12.))
                        .text_color(colors.text_muted)
                        .child(strings.config_unsaved),
                )
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn range_row(
        &self,
        id: &str,
        part: Part,
        upper: bool,
        label: &'static str,
        value: u8,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let target = id.to_string();
        let page = cx.weak_entity();
        let release = page.clone();
        let control = slider(
            value,
            self.dragging == Some((part, upper)),
            colors,
            move |value, _, cx| {
                // A falha só ocorre se a página já foi destruída.
                let _ = page.update(cx, |page, cx| {
                    page.set_value(&target, part, upper, value, cx);
                });
            },
            move |_, cx| {
                let _ = release.update(cx, |page, cx| {
                    if page.dragging.take().is_some() {
                        cx.notify();
                    }
                });
            },
        );
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .w(px(90.))
                    .text_size(px(11.5))
                    .text_color(colors.text_muted)
                    .child(label),
            )
            .child(control)
            .child(
                div()
                    .w(px(36.))
                    .text_size(px(11.5))
                    .text_color(colors.text_secondary)
                    .child(format!("{value}%")),
            )
    }
}
