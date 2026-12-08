//! A configuração do controle escolhido: o perfil, as faixas e o salvamento.

use gpui::{Context, Div, IntoElement, ParentElement as _, Styled as _, Window, div, px};
use wc_core::{
    Controller,
    input::Stick,
    profile::{Config, ControllerProfiles, Part, Range},
};

use super::{ControlsPage, live};
use crate::{
    assets::IconName,
    components::{
        ButtonStyle, Tooltip, button, icon, icon_button, menu, menu_item, popover, range_bar,
        select,
    },
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

const SELECT_WIDTH: f32 = 200.;

/// O nome mostrado: o padrão não tem nome guardado.
pub fn profile_name(profiles: &ControllerProfiles, index: usize, strings: &Strings) -> String {
    match profiles.profiles.get(index) {
        Some(profile) if !profile.is_default() => profile.name.clone(),
        _ => strings.profile_default.to_string(),
    }
}

/// O nome precedido da posição: "1. Padrão".
fn numbered(profiles: &ControllerProfiles, index: usize, strings: &Strings) -> String {
    format!("{}. {}", index + 1, profile_name(profiles, index, strings))
}

/// A posição do perfil na lista, num quadrado antes do nome.
pub fn number_chip(index: usize, colors: Palette) -> Div {
    div()
        .size(px(18.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .border_1()
        .border_color(colors.text_muted.opacity(0.45))
        .text_size(px(10.5))
        .text_color(colors.text_secondary)
        .child((index + 1).to_string())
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
        let (selected, current) = (profiles.selected, profiles.current().clone());
        change(&mut profiles);
        // Outro perfil em uso desfaz o que não foi salvo; mudar de posição ou de
        // nome, não.
        let same = *profiles.current() == current
            || (profiles.selected == selected && profiles.current().config == current.config);
        if !same {
            self.drafts.remove(id);
            self.applied.remove(id);
        }
        Settings::set_profiles(profiles, cx);
        self.profile_menu = false;
        cx.notify();
    }

    /// Se o que está na tela ainda não foi aplicado nem salvo.
    fn is_pending(&self, id: &str, cx: &Context<Self>) -> bool {
        let in_use = self
            .applied
            .get(id)
            .copied()
            .unwrap_or_else(|| Settings::profiles(id, cx).current().config);
        self.config(id, cx) != in_use
    }

    /// Passa a usar o que está na tela, sem salvar.
    fn apply(&mut self, id: &str, cx: &mut Context<Self>) {
        let config = self.config(id, cx);
        if config == Settings::profiles(id, cx).current().config {
            self.applied.remove(id);
        } else {
            self.applied.insert(id.to_string(), config);
        }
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
        let draft = self.drafts.remove(id);
        // Salvar o que está na tela substitui o que só estava aplicado.
        self.applied.remove(id);
        if let Some(config) = draft {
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
        cx.notify();
    }

    /// Volta ao que está salvo, inclusive o que já tinha sido aplicado.
    fn cancel(&mut self, id: &str, cx: &mut Context<Self>) {
        self.drafts.remove(id);
        self.applied.remove(id);
        cx.notify();
    }

    /// O aviso sobre o controle escolhido, flutuando no canto: no meio do
    /// formulário, ele o empurrava enquanto o usuário arrastava um ponto.
    pub(super) fn render_banner(
        &self,
        id: &str,
        strings: &'static Strings,
        colors: Palette,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let pending = self.is_pending(id, cx);
        let (color, text) = if self.refused.as_deref() == Some(id) {
            (colors.warning, strings.controls_silence_error)
        } else if pending && self.drafts.contains_key(id) {
            (colors.warning, strings.config_unsaved)
        } else if !pending && self.applied.contains_key(id) {
            (colors.accent, strings.config_applied)
        } else {
            return None;
        };
        let banner = div()
            .absolute()
            .top(px(18.))
            .right(px(28.))
            .max_w(px(400.))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(14.))
            .py(px(9.))
            .rounded(px(10.))
            .border_1()
            .border_color(color)
            .bg(colors.raised)
            .shadow_md()
            .text_size(px(12.))
            .child(icon(IconName::Warning, 15., color).flex_none())
            .child(div().min_w_0().child(text));
        Some(banner)
    }

    /// Os analógicos: o desenho de cada um com a barra em pé da zona morta e do
    /// alcance do lado de fora. `raw` é a posição lida do aparelho.
    pub(super) fn render_sticks(
        &self,
        id: &str,
        raw: &[Stick],
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let config = self.config(id, cx);
        [Part::LeftStick, Part::RightStick]
            .into_iter()
            .zip(raw)
            .map(|(part, &position)| {
                let name = match part {
                    Part::LeftStick => strings.test_left_stick,
                    _ => strings.test_right_stick,
                };
                let range = config.range(part);
                // A barra mostra a distância do centro, antes dos ajustes.
                let distance = position.x.hypot(position.y).min(1.);
                let bar = div()
                    .h(px(live::STICK))
                    .child(self.range_control(id, part, true, distance, range, colors, cx));
                let adjusted = Config::apply_stick(range, position);
                let drawing = live::stick(name, adjusted, range, colors);
                let row = div().flex().items_start().gap(px(6.));
                let row = if part == Part::LeftStick {
                    row.child(bar).child(drawing)
                } else {
                    row.child(drawing).child(bar)
                };
                let small = |text| {
                    div()
                        .text_size(px(11.5))
                        .text_color(colors.text_muted)
                        .child(text)
                };
                div()
                    // Fixa: os números mudam de tamanho e moveriam o analógico.
                    .w(px(live::SLOT))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(row)
                    .child(small(format!(
                        "{}: {}%",
                        strings.config_dead_zone, range.min
                    )))
                    .child(small(format!("{}: {}%", strings.config_reach, range.max)))
            })
            .collect()
    }

    /// Uma barra de limites ligada à parte `part` do controle `id`.
    #[allow(clippy::too_many_arguments)]
    fn range_control(
        &self,
        id: &str,
        part: Part,
        vertical: bool,
        value: f32,
        range: Range,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let dragging = self
            .dragging
            .filter(|(dragged, _)| *dragged == part)
            .map(|(_, upper)| upper);
        let target = id.to_string();
        let page = cx.weak_entity();
        let release = page.clone();
        range_bar(
            vertical,
            value,
            range,
            dragging,
            colors,
            move |upper, value, _, cx| {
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
        )
    }

    /// Os gatilhos: o aperto do aparelho em cada barra, os pontos de mínimo e
    /// máximo sobre ela e, ao lado, quanto isso vale com eles. `pressed` é o
    /// curso lido, de 0 a 1.
    pub(super) fn render_triggers(
        &self,
        id: &str,
        pressed: &[f32],
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let config = self.config(id, cx);
        let bars = [Part::LeftTrigger, Part::RightTrigger]
            .into_iter()
            .zip(pressed)
            .map(|(part, &value)| {
                let name = match part {
                    Part::LeftTrigger => "LT",
                    _ => "RT",
                };
                let range = config.range(part);
                let bar = self.range_control(id, part, false, value, range, colors, cx);
                let small = |color| div().text_size(px(11.5)).text_color(color);
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(small(colors.text_secondary).w(px(20.)).child(name))
                            .child(bar)
                            .child(
                                small(colors.text)
                                    .w(px(36.))
                                    .child(format!("{:.0}%", range.apply(value) * 100.)),
                            ),
                    )
                    .child(small(colors.text_muted).pl(px(30.)).child(format!(
                        "{}: {}% · {}: {}%",
                        strings.config_min, range.min, strings.config_max, range.max
                    )))
            });
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .max_w(px(460.))
            .children(bars)
    }

    /// Perfil, gerenciar, silenciar e, à direita, cancelar e salvar. Com
    /// alterações por salvar, a troca de perfil fica travada para nada se perder.
    pub(super) fn render_actions(
        &self,
        controller: &Controller,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let profiles = Settings::profiles(&controller.id, cx);
        // Há algo a salvar ou desfazer; e algo que ainda nem foi aplicado.
        let changed =
            self.drafts.contains_key(&controller.id) || self.applied.contains_key(&controller.id);
        let pending = self.is_pending(&controller.id, cx);
        // Trocar de perfil agora perderia o que está sendo editado.
        let edited = pending && self.drafts.contains_key(&controller.id);
        let id = profiles.controller.clone();
        let trigger = select(
            "profile-select",
            numbered(&profiles, profiles.selected, strings).into(),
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
                    numbered(&profiles, index, strings),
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
        let manage = icon_button(
            "profile-manage",
            IconName::Settings,
            strings.profile_manage,
            !edited,
            colors,
            cx.listener(move |this, _, _, cx| this.manage(target.clone(), cx)),
        );

        let label = if self.changing.as_deref() == Some(controller.id.as_str()) {
            strings.controls_waiting
        } else if controller.silenced {
            strings.controls_unsilence
        } else {
            strings.controls_silence
        };
        let target = controller.clone();
        // A explicação aparece ao pousar o ponteiro sobre o botão.
        let silence = Tooltip::new(
            "controls-silence-help",
            strings.controls_silence_body,
            button(
                "controls-silence",
                label,
                ButtonStyle::Secondary,
                self.changing.is_none(),
                colors,
                cx.listener(move |this, _, _, cx| this.toggle_silenced(target.clone(), cx)),
            ),
        );

        let target = id.clone();
        let cancel = button(
            "config-cancel",
            strings.config_cancel,
            ButtonStyle::Secondary,
            changed,
            colors,
            cx.listener(move |this, _, _, cx| this.cancel(&target, cx)),
        );
        let target = id.clone();
        let apply = button(
            "config-apply",
            strings.config_apply,
            ButtonStyle::Secondary,
            pending,
            colors,
            cx.listener(move |this, _, _, cx| this.apply(&target, cx)),
        );
        let target = id.clone();
        let save = button(
            "config-save",
            strings.config_save,
            ButtonStyle::Primary,
            changed,
            colors,
            cx.listener(move |this, _, _, cx| this.save(&target, cx)),
        );

        div().pt(px(8.)).child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .relative()
                        .w(px(SELECT_WIDTH))
                        .child(trigger)
                        .children(list),
                )
                .child(manage)
                .child(silence)
                // Empurra cancelar e salvar para a direita.
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(cancel)
                        .child(apply)
                        .child(save),
                ),
        )
    }
}
