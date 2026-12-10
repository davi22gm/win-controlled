//! O campo de codinome dos itens de mesmo nome.

use std::path::{Path, PathBuf};

use gpui::{
    AppContext as _, Context, Div, Entity, ParentElement as _, Styled as _, Subscription, div, px,
};
use wc_core::backups::Backup;

use super::BackupsPage;
use crate::{
    components::{TextInput, TextInputEvent},
    i18n::Strings,
    theme::Palette,
};

const FIELD_WIDTH: f32 = 200.;

pub(super) struct CodenameField {
    source: PathBuf,
    input: Entity<TextInput>,
    _changes: Subscription,
}

impl BackupsPage {
    /// Recria os campos quando a lista de itens muda. Um item tem campo se outro
    /// tem o mesmo nome ou se já ganhou um codinome.
    pub(super) fn sync_codenames(&mut self, cx: &mut Context<Self>) {
        self.codename_fields.clear();
        let Some(draft) = self.current().map(|entry| entry.draft.clone()) else {
            return;
        };
        for source in &draft.sources {
            if !draft.shares_name(source) && !draft.codenames.contains_key(source) {
                continue;
            }
            let input = cx.new(|cx| TextInput::new(|strings| strings.bk_codename, cx));
            let text = draft.codenames.get(source).cloned().unwrap_or_default();
            input.update(cx, |input, cx| input.set_content(text, cx));
            let edited = source.clone();
            let changes = cx.subscribe(&input, move |this, input, _: &TextInputEvent, cx| {
                let text = input.read(cx).content().to_string();
                this.edit(cx, |draft| {
                    if text.trim().is_empty() {
                        draft.codenames.remove(&edited);
                    } else {
                        draft.codenames.insert(edited.clone(), text);
                    }
                });
            });
            self.codename_fields.push(CodenameField {
                source: source.clone(),
                input,
                _changes: changes,
            });
        }
    }

    /// O campo abaixo de um item, com o nome que ele terá na cópia.
    pub(super) fn render_codename(
        &self,
        draft: &Backup,
        source: &Path,
        strings: &'static Strings,
        colors: Palette,
    ) -> Option<Div> {
        let field = self
            .codename_fields
            .iter()
            .find(|field| field.source == source)?;
        let at = draft.sources.iter().position(|other| other == source)?;
        let name = draft.item_names().get(at)?.to_string_lossy().into_owned();
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .pl(px(35.))
                .pb(px(4.))
                .child(
                    div()
                        .flex_none()
                        .w(px(FIELD_WIDTH))
                        .child(field.input.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(11.5))
                        .text_color(colors.text_muted)
                        .child(format!("{}: {name}", strings.bk_codename_result)),
                ),
        )
    }
}
