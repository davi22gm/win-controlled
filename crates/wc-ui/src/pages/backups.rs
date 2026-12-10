//! Página de backups: à esquerda a busca e a lista, à direita o cadastro do
//! escolhido. Sem nenhum backup, só o convite para criar o primeiro. Os
//! resultados aparecem em um aviso. Veio do Backup-E.

mod codenames;
mod dialog;
mod estimate;
mod form;
mod rename;
mod runner;
mod storage;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    time::Duration,
};

use gpui::{
    AppContext as _, ClickEvent, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    Window, div, prelude::FluentBuilder as _, px,
};
use wc_core::backups::{Backup, Library, clock::Clock, copies, cron, usage::Usage};

use self::{
    estimate::{Scan, Speed},
    runner::{Job, Status},
};
use super::{scaffold, search::matches};
use crate::{
    assets::IconName,
    components::{
        ButtonStyle, ScrollbarState, TextInput, TextInputEvent, button, icon, icon_button,
        scroll_area, toast,
    },
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

/// Largura da coluna com a busca e a lista.
const LIST_WIDTH: f32 = 220.;
/// Tempo para o usuário achar o aviso e ler.
const TOAST: Duration = Duration::from_millis(8000);

/// Um item da lista.
struct Entry {
    id: usize,
    /// Como está gravado; `None` enquanto é novo.
    saved: Option<Backup>,
    /// Como está no formulário.
    draft: Backup,
}

impl Entry {
    fn changed(&self) -> bool {
        self.saved.as_ref() != Some(&self.draft)
    }
}

/// O aviso de um resultado.
struct Toast {
    ok: bool,
    message: String,
}

pub struct BackupsPage {
    library: Library,
    usage: Usage,
    clock: Clock,
    /// As cópias esperando a vez e as pastas (pelo nome do backup) em uso.
    queue: VecDeque<Job>,
    running: HashSet<String>,
    /// O estado da cópia de cada backup.
    statuses: HashMap<usize, Status>,
    /// Backups cujas cópias estão sendo apagadas ou renomeadas.
    deleting: HashSet<usize>,
    renaming: HashSet<usize>,
    /// Pastas sendo somadas e as que não puderam ser.
    recounting: HashSet<PathBuf>,
    recount_failed: HashSet<PathBuf>,
    entries: Vec<Entry>,
    selected: Option<usize>,
    next_id: usize,
    search: Entity<TextInput>,
    name: Entity<TextInput>,
    cron: [Entity<TextInput>; cron::FIELDS],
    codename_fields: Vec<codenames::CodenameField>,
    scan: Option<Scan>,
    speeds: HashMap<PathBuf, Speed>,
    list_scroll: ScrollbarState,
    form_scroll: ScrollbarState,
    /// A exclusão aguardando confirmação.
    dialog: Option<dialog::DeleteDialog>,
    /// Um salvamento que muda nomes nas cópias, aguardando a resposta.
    rename_dialog: Option<rename::RenameDialog>,
    /// Quantas vezes se perguntou sobre renomear.
    requests: usize,
    /// Cliques no interruptor de ativo; cada um reinicia a animação.
    flips: usize,
    toast: Option<Toast>,
    toast_task: Option<Task<()>>,
    /// Muda a cada aviso, para a animação recomeçar.
    toasts: usize,
    _subscriptions: Vec<Subscription>,
}

impl BackupsPage {
    pub fn new(
        (library, backups): (Library, Vec<Backup>),
        clock: Clock,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| TextInput::new(|strings| strings.bk_backups_search, cx));
        let name = cx.new(|cx| TextInput::new(|strings| strings.bk_backup_name_placeholder, cx));
        let cron: [Entity<TextInput>; cron::FIELDS] =
            std::array::from_fn(|_| cx.new(|cx| TextInput::new(|_| "*", cx)));

        let mut subscriptions = vec![
            cx.subscribe(&search, |_, _, _: &TextInputEvent, cx| cx.notify()),
            cx.subscribe(&name, |this: &mut Self, name, _: &TextInputEvent, cx| {
                let text = name.read(cx).content().to_string();
                this.edit(cx, |draft| draft.name = text);
            }),
        ];
        for field in &cron {
            subscriptions.push(cx.subscribe(field, |this, _, _: &TextInputEvent, cx| {
                let schedule = this
                    .cron
                    .each_ref()
                    .map(|field| field.read(cx).content().replace(char::is_whitespace, ""))
                    .join(" ");
                this.edit(cx, |draft| draft.schedule = schedule);
                this.mark_cron(cx);
            }));
        }

        let entries: Vec<Entry> = backups
            .into_iter()
            .enumerate()
            .map(|(id, backup)| Entry {
                id,
                saved: Some(backup.clone()),
                draft: backup,
            })
            .collect();
        let first = entries.first().map(|entry| entry.id);
        let mut page = Self {
            clock,
            queue: VecDeque::new(),
            running: HashSet::new(),
            statuses: HashMap::new(),
            deleting: HashSet::new(),
            renaming: HashSet::new(),
            usage: library.usage(),
            recounting: HashSet::new(),
            recount_failed: HashSet::new(),
            library,
            next_id: entries.len(),
            entries,
            selected: None,
            search,
            name,
            cron,
            codename_fields: Vec::new(),
            scan: None,
            speeds: HashMap::new(),
            list_scroll: ScrollbarState::default(),
            form_scroll: ScrollbarState::default(),
            dialog: None,
            rename_dialog: None,
            requests: 0,
            flips: 0,
            toast: None,
            toast_task: None,
            toasts: 0,
            _subscriptions: subscriptions,
        };
        // Só escolhe; medir fica para quando a página for mostrada.
        page.selected = first;
        page.sync_fields(cx);
        page.start_schedule(cx);
        page
    }

    /// Chamada ao mostrar a página: o disco pode ter mudado desde a última vez.
    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.clear(cx));
        self.close_dialog(cx);
        self.flips = 0;
        self.scan = None;
        self.speeds.clear();
        self.recount_failed.clear();
        self.measure(cx);
        cx.notify();
    }

    fn current(&self) -> Option<&Entry> {
        let selected = self.selected?;
        self.entries.iter().find(|entry| entry.id == selected)
    }

    fn entry_mut(&mut self, id: usize) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }

    /// O cadastro como está gravado.
    fn saved(&self, id: usize) -> Option<Backup> {
        self.entries
            .iter()
            .find(|entry| entry.id == id)
            .and_then(|entry| entry.saved.clone())
    }

    /// Altera o que está no formulário.
    fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Backup)) {
        if let Some(entry) = self.selected.and_then(|id| self.entry_mut(id)) {
            change(&mut entry.draft);
            cx.notify();
        }
    }

    fn select(&mut self, id: usize, cx: &mut Context<Self>) {
        self.selected = Some(id);
        self.form_scroll = ScrollbarState::default();
        self.flips = 0;
        self.sync_fields(cx);
        self.measure(cx);
        cx.notify();
    }

    /// Leva o que está no item escolhido para os campos de texto.
    fn sync_fields(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.current().map(|entry| entry.draft.clone()) else {
            return;
        };
        for (field, text) in self.cron.iter().zip(cron::fields(&draft.schedule)) {
            let text = text.to_owned();
            field.update(cx, |field, cx| field.set_content(text, cx));
        }
        self.name
            .update(cx, |name, cx| name.set_content(draft.name, cx));
        self.mark_cron(cx);
        self.sync_codenames(cx);
    }

    fn mark_cron(&mut self, cx: &mut Context<Self>) {
        for (index, field) in self.cron.iter().enumerate() {
            field.update(cx, |field, cx| {
                let invalid = !cron::is_valid_field(index, &field.content());
                field.set_invalid(invalid, cx);
            });
        }
    }

    fn create(&mut self, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.clear(cx));
        // Um cadastro novo por vez: o que está em aberto volta à tela.
        if let Some(entry) = self.entries.iter().find(|entry| entry.saved.is_none()) {
            let id = entry.id;
            self.select(id, cx);
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        let storage = &Settings::preferences(cx).backup_dir;
        let draft = Backup {
            destinations: storage.iter().cloned().collect(),
            ..Backup::default()
        };
        self.entries.push(Entry {
            id,
            saved: None,
            draft,
        });
        self.select(id, cx);
    }

    /// Desfaz as alterações; um item novo sai da lista.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected else { return };
        let Some(entry) = self.entry_mut(id) else {
            return;
        };
        match entry.saved.clone() {
            Some(saved) => {
                entry.draft = saved;
                self.select(id, cx);
            }
            None => self.remove(id, cx),
        }
    }

    /// Tira o item da lista. Se era o mostrado, passa ao primeiro.
    fn remove(&mut self, id: usize, cx: &mut Context<Self>) {
        self.entries.retain(|entry| entry.id != id);
        self.statuses.remove(&id);
        if self.selected == Some(id) {
            self.selected = None;
            self.scan = None;
            if let Some(next) = self.entries.first().map(|entry| entry.id) {
                self.select(next, cx);
            }
        }
        cx.notify();
    }

    /// Grava os já salvos, pondo `replacement` no lugar do item `id`. Avisa se
    /// não der.
    fn write(&mut self, id: usize, replacement: Option<&Backup>, cx: &mut Context<Self>) -> bool {
        let backups: Vec<Backup> = self
            .entries
            .iter()
            .filter_map(|entry| {
                if entry.id == id {
                    replacement.cloned()
                } else {
                    entry.saved.clone()
                }
            })
            .collect();
        let written = self
            .library
            .save(&backups)
            .inspect_err(|error| wc_core::log!("não foi possível gravar os backups: {error}"));
        if written.is_err() {
            let message = Settings::strings(cx).bk_save_failed.to_owned();
            self.show_toast(false, message, cx);
        }
        written.is_ok()
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.current() else { return };
        if entry.draft.problem().is_some() || self.name_taken(entry.id, &entry.draft.name) {
            return;
        }
        let (id, mut backup) = (entry.id, entry.draft.clone());
        backup.name = backup.name.trim().to_owned();
        backup.tidy_codenames();
        if let Some(old) = self.saved(id) {
            let renames = old.renames_to(&backup);
            if !renames.is_empty() {
                self.ask_rename(id, old, backup, renames, cx);
                return;
            }
        }
        self.commit(id, backup, cx);
    }

    /// Grava o cadastro do item `id` e atualiza a tela.
    fn commit(&mut self, id: usize, backup: Backup, cx: &mut Context<Self>) -> bool {
        let written = self.write(id, Some(&backup), cx);
        if written {
            if let Some(entry) = self.entry_mut(id) {
                entry.saved = Some(backup.clone());
                entry.draft = backup;
            }
            self.sync_fields(cx);
            let message = Settings::strings(cx).bk_toast_saved.to_owned();
            self.show_toast(true, message, cx);
        }
        cx.notify();
        written
    }

    /// Esquece os totais de cópias que foram apagadas.
    fn forget_usage(&mut self, backup: &Backup) {
        for destination in &backup.destinations {
            self.usage
                .remove(&copies::folder(destination, &backup.name));
        }
    }

    /// Se outro backup já usa o nome, e com ele a mesma pasta nos destinos.
    fn name_taken(&self, id: usize, name: &str) -> bool {
        let name = name.trim().to_lowercase();
        self.entries.iter().any(|entry| {
            entry.id != id
                && entry
                    .saved
                    .as_ref()
                    .is_some_and(|saved| saved.name.to_lowercase() == name)
        })
    }

    /// Vale na hora, sem passar pelo Salvar, e não leva o que está sendo editado.
    fn toggle_enabled(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.current() else { return };
        let Some(mut saved) = entry.saved.clone() else {
            return;
        };
        let id = entry.id;
        saved.enabled = !saved.enabled;
        if self.write(id, Some(&saved), cx) {
            self.flips += 1;
            if let Some(entry) = self.entry_mut(id) {
                entry.draft.enabled = saved.enabled;
                entry.saved = Some(saved);
            }
        }
        cx.notify();
    }

    fn show_toast(&mut self, ok: bool, message: String, cx: &mut Context<Self>) {
        self.toast = Some(Toast { ok, message });
        self.toasts += 1;
        self.toast_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST).await;
            // A falha só ocorre se a página já foi destruída.
            let _ = this.update(cx, |this, cx| {
                this.toast = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn render_toast(&self, colors: Palette) -> Option<impl IntoElement + use<>> {
        let shown = self.toast.as_ref()?;
        Some(toast(
            "backups-toast",
            self.toasts,
            shown.ok,
            shown.message.clone(),
            colors,
        ))
    }

    fn render_empty(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(
                div()
                    .size(px(88.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(colors.selected)
                    .child(icon(IconName::Backups, 40., colors.accent)),
            )
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(strings.bk_backups_empty_title),
            )
            .child(
                div()
                    .text_color(colors.text_muted)
                    .child(strings.bk_backups_empty_body),
            )
            .child(button(
                "backups-create",
                strings.bk_backups_create,
                ButtonStyle::Primary,
                true,
                colors,
                cx.listener(|this, _, _, cx| this.create(cx)),
            ))
    }

    fn render_list(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let query = self.search.read(cx).content().to_string();
        let items: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| matches(&query, &[&entry.draft.name]))
            .map(|entry| {
                let id = entry.id;
                let name = if entry.draft.name.trim().is_empty() {
                    strings.bk_backup_unnamed.to_owned()
                } else {
                    entry.draft.name.clone()
                };
                let note = if self.deleting.contains(&id) {
                    Some(strings.bk_delete_working)
                } else if matches!(self.statuses.get(&id), Some(Status::Running)) {
                    Some(strings.bk_run_running)
                } else if entry.changed() {
                    Some(strings.bk_backup_unsaved)
                } else {
                    (!entry.draft.enabled).then_some(strings.bk_backup_inactive)
                };
                list_item(
                    id,
                    name,
                    note,
                    self.selected == Some(id),
                    colors,
                    cx.listener(move |this, _, _, cx| this.select(id, cx)),
                )
            })
            .collect();
        let none_found = items.is_empty();
        let add = icon_button(
            "backups-add",
            IconName::Plus,
            strings.bk_add_backup,
            true,
            colors,
            cx.listener(|this, _, _, cx| this.create(cx)),
        );

        let rows = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(items)
            .when(none_found, |rows| {
                rows.child(
                    div()
                        .px(px(10.))
                        .text_color(colors.text_muted)
                        .child(strings.settings_no_results),
                )
            });

        div()
            .w(px(LIST_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(10.))
            .pr(px(14.))
            .border_r_1()
            .border_color(colors.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().flex_1().min_w_0().child(self.search.clone()))
                    .child(add),
            )
            .child(scroll_area("backups-list", &self.list_scroll, colors, rows))
    }
}

impl Render for BackupsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Settings::palette(window.appearance(), cx);
        let strings = Settings::strings(cx);

        let body = if self.entries.is_empty() {
            self.render_empty(strings, colors, cx)
        } else {
            let list = self.render_list(strings, colors, cx);
            let content = self.current().is_some().then(|| {
                let form = self.render_form(strings, colors, cx);
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(scroll_area("backup-form", &self.form_scroll, colors, form))
                    .child(self.render_actions(strings, colors, cx))
            });
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap(px(18.))
                .child(list)
                .child(div().flex_1().min_w_0().h_full().children(content))
        };

        let dialog = self.render_dialog(strings, colors, window, cx);
        let rename = self.render_rename_dialog(strings, colors, window, cx);
        let page = scaffold(
            strings.nav_backups,
            strings.bk_backups_subtitle,
            colors,
            body,
        );
        div()
            .relative()
            .size_full()
            .child(page)
            .children(self.render_toast(colors))
            .children(dialog)
            .children(rename)
    }
}

/// Um backup na lista, marcado quando é o mostrado.
fn list_item(
    id: usize,
    name: String,
    note: Option<&'static str>,
    active: bool,
    colors: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let color = if active {
        colors.text
    } else {
        colors.text_muted
    };

    div()
        .id(("backup-item", id))
        .h(px(34.))
        .px(px(10.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .rounded(px(9.))
        .cursor_pointer()
        .text_color(color)
        .when(active, |item| item.bg(colors.selected))
        .when(!active, |item| item.hover(|style| style.bg(colors.hover)))
        .on_click(on_click)
        .child(icon(IconName::Backups, 16., color))
        .child(div().flex_1().min_w_0().truncate().child(name))
        .children(note.map(|note| {
            div()
                .text_size(px(10.5))
                .text_color(colors.warning)
                .child(note)
        }))
}
