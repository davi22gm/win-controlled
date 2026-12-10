//! A barra de título, os menus dela e a navegação entre as páginas.

use super::*;

impl Shell {
    pub(super) fn toggle_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.open_menu = (self.open_menu != Some(menu)).then_some(menu);
        cx.notify();
    }

    pub(super) fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.open_menu.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn render_title_bar(
        &self,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("title-bar")
            .window_control_area(WindowControlArea::Drag)
            .h(px(TITLE_BAR_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .child(
                div()
                    .w(px(SIDEBAR_WIDTH))
                    .flex()
                    .justify_center()
                    .child(icon(IconName::Logo, 22., colors.accent)),
            )
            .child(
                div()
                    .pl(px(4.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(crate::APP_NAME),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .mr(px(10.))
                    .child(self.render_theme_picker(strings, colors, window, cx))
                    .child(self.render_language_picker(strings, colors, window, cx)),
            )
            .child(window_controls(window, colors))
    }

    pub(super) fn render_theme_picker(
        &self,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current = Settings::preferences(cx).theme;
        let open = self.open_menu == Some(Menu::Theme);
        let options = [
            (
                "theme-system",
                ThemePreference::System,
                strings.theme_system,
            ),
            ("theme-light", ThemePreference::Light, strings.theme_light),
            ("theme-dark", ThemePreference::Dark, strings.theme_dark),
        ];

        div()
            .relative()
            .child(
                title_bar_button("theme-button", open, colors)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_menu(Menu::Theme, cx)))
                    .child(icon(theme_icon(current), 16., colors.text_secondary)),
            )
            .when(open, |picker| {
                let items = options.map(|(id, preference, label)| {
                    menu_item(
                        id,
                        Some(theme_icon(preference)),
                        label,
                        preference == current,
                        colors,
                        cx.listener(move |this, _, _, cx| {
                            Settings::set_theme(preference, cx);
                            this.close_menu(cx);
                        }),
                    )
                });
                let content = menu(strings.theme, colors).children(items);
                picker.child(popover(window, content, Self::dismisser(cx)))
            })
    }

    pub(super) fn render_language_picker(
        &self,
        strings: &'static Strings,
        colors: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current = Settings::preferences(cx).language;
        let open = self.open_menu == Some(Menu::Language);
        let system = format!(
            "{} · {}",
            strings.language_system,
            Settings::system_language(cx).native_name()
        );
        let options = [
            ("language-system", LanguagePreference::System, system),
            (
                "language-en",
                LanguagePreference::English,
                Language::English.native_name().to_owned(),
            ),
            (
                "language-pt-br",
                LanguagePreference::PortugueseBrazil,
                Language::PortugueseBrazil.native_name().to_owned(),
            ),
        ];

        div()
            .relative()
            .child(
                title_bar_button("language-button", open, colors)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_menu(Menu::Language, cx)))
                    .child(icon(IconName::Globe, 16., colors.text_secondary))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(colors.text_secondary)
                            .child(Settings::language(cx).short_code()),
                    ),
            )
            .when(open, |picker| {
                let items = options.map(|(id, preference, label)| {
                    menu_item(
                        id,
                        None,
                        label,
                        preference == current,
                        colors,
                        cx.listener(move |this, _, _, cx| {
                            Settings::set_language(preference, cx);
                            this.close_menu(cx);
                        }),
                    )
                });
                let content = menu(strings.language, colors).children(items);
                picker.child(popover(window, content, Self::dismisser(cx)))
            })
    }

    /// Fecha o menu aberto a partir de um componente sem acesso à `Shell`.
    pub(super) fn dismisser(cx: &mut Context<Self>) -> impl Fn(&mut Window, &mut App) + use<> {
        let shell = cx.weak_entity();
        move |_, cx| {
            // A falha só ocorre se a janela já foi destruída.
            let _ = shell.update(cx, |this, cx| this.close_menu(cx));
        }
    }

    /// A navegação horizontal, abaixo da barra de título.
    pub(super) fn render_top_nav(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tab = |page: Page| {
            nav_tab(
                page.id(),
                page.icon(),
                page.title(strings),
                self.page == page,
                colors,
                cx.listener(move |this, _, window, cx| this.show(page, window, cx)),
            )
        };

        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(12.))
            .pb(px(8.))
            .child(tab(Page::Controls))
            .child(tab(Page::Screenshots))
            .child(tab(Page::Backups))
            .child(tab(Page::Utilities))
            .child(div().flex_1())
            .child(tab(Page::Settings))
    }

    pub(super) fn render_sidebar(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let item = |page: Page| {
            sidebar_item(
                page.id(),
                page.icon(),
                page.title(strings),
                self.page == page,
                colors,
                cx.listener(move |this, _, window, cx| this.show(page, window, cx)),
            )
        };

        div()
            .w(px(SIDEBAR_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .pt(px(4.))
            .pb(px(12.))
            .gap(px(6.))
            .child(item(Page::Controls))
            .child(item(Page::Screenshots))
            .child(item(Page::Backups))
            .child(item(Page::Utilities))
            .child(div().flex_1())
            .child(item(Page::Settings))
    }
}

pub(super) const fn theme_icon(preference: ThemePreference) -> IconName {
    match preference {
        ThemePreference::System => IconName::Monitor,
        ThemePreference::Light => IconName::Sun,
        ThemePreference::Dark => IconName::Moon,
    }
}
