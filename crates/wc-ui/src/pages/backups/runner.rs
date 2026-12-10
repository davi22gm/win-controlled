//! Faz as cópias, pedidas à mão ou pelo intervalo. Backups diferentes copiam ao
//! mesmo tempo. Segue funcionando com a janela na bandeja.

use std::time::Duration;

use gpui::{
    AppContext as _, Context, Div, IntoElement as _, ParentElement as _, Styled as _, div, px,
};
use wc_core::backups::{Backup, copies, cron, run};

use super::{BackupsPage, form::card};
use crate::{
    components::{ButtonStyle, button},
    i18n::Strings,
    settings::Settings,
    theme::Palette,
};

/// Menor que um minuto, para nenhum minuto passar sem ser visto.
const TICK: Duration = Duration::from_secs(10);

/// Uma cópia pedida.
#[derive(Debug, Clone, Copy)]
pub(super) struct Job {
    id: usize,
    manual: bool,
}

#[derive(Debug, Clone)]
pub(super) enum Status {
    Queued,
    Running,
    Finished {
        stamp: String,
        /// Os destinos que não receberam a cópia, com o motivo.
        failures: Vec<String>,
    },
}

impl BackupsPage {
    /// Confere o intervalo enquanto o app estiver aberto.
    pub(super) fn start_schedule(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |page, cx| {
            let mut last = None;
            loop {
                // Falha apenas se a página já foi destruída.
                let alive = page.update(cx, |page, cx| {
                    let now = (page.clock)();
                    let minute = (now.year, now.month, now.day, now.hour, now.minute);
                    if last != Some(minute) {
                        last = Some(minute);
                        page.run_due(cx);
                    }
                });
                if alive.is_err() {
                    break;
                }
                cx.background_executor().timer(TICK).await;
            }
        })
        .detach();
    }

    /// Pede a cópia dos ativos cujo intervalo cai neste minuto.
    fn run_due(&mut self, cx: &mut Context<Self>) {
        let now = (self.clock)();
        let due: Vec<usize> = self
            .entries
            .iter()
            .filter(|entry| {
                entry
                    .saved
                    .as_ref()
                    .is_some_and(|saved| saved.enabled && cron::matches(&saved.schedule, now))
            })
            .map(|entry| entry.id)
            .collect();
        for id in due {
            self.enqueue(id, false, cx);
        }
    }

    /// Se este backup está copiando, esperando ou tendo as cópias apagadas ou
    /// renomeadas.
    pub(super) fn busy(&self, id: usize) -> bool {
        self.renaming.contains(&id) || self.copying(id)
    }

    /// Se não dá para pedir uma cópia: já há uma, ou as cópias estão saindo.
    fn copying(&self, id: usize) -> bool {
        self.deleting.contains(&id)
            || matches!(
                self.statuses.get(&id),
                Some(Status::Queued | Status::Running)
            )
    }

    fn enqueue(&mut self, id: usize, manual: bool, cx: &mut Context<Self>) {
        // Durante uma renomeação o pedido entra na fila.
        if self.copying(id) {
            return;
        }
        self.statuses.insert(id, Status::Queued);
        self.queue.push_back(Job { id, manual });
        self.start_ready(cx);
        cx.notify();
    }

    /// Começa tudo o que pode. Só espera quem usaria a mesma pasta de uma cópia
    /// em andamento, como um backup renomeado com o nome antigo já reaproveitado.
    pub(super) fn start_ready(&mut self, cx: &mut Context<Self>) {
        for job in std::mem::take(&mut self.queue) {
            let Some(backup) = self.saved(job.id) else {
                self.statuses.remove(&job.id);
                continue;
            };
            if self.running.insert(backup.name.to_lowercase()) {
                self.start(job, backup, cx);
            } else {
                self.queue.push_back(job);
            }
        }
    }

    fn start(&mut self, job: Job, backup: Backup, cx: &mut Context<Self>) {
        self.statuses.insert(job.id, Status::Running);
        let time = (self.clock)();
        let stamp = copies::stamp(time, job.manual);
        let name = backup.name.clone();
        let task = cx.background_spawn(async move { run::run(&backup, time, job.manual) });
        cx.spawn(async move |page, cx| {
            let outcomes = task.await;
            // Falha apenas se a página já foi destruída.
            let _ = page.update(cx, |page, cx| {
                let mut failures = Vec::new();
                for outcome in outcomes {
                    let folder = copies::folder(&outcome.destination, &name);
                    match outcome.result {
                        Ok(bytes) => page.usage.add(&folder, bytes),
                        Err(error) => {
                            wc_core::log!("a cópia de \"{name}\" falhou: {error}");
                            failures.push(error.to_string());
                        }
                    }
                }
                let strings = Settings::strings(cx);
                let ok = failures.is_empty();
                let title = if ok {
                    strings.bk_toast_done
                } else {
                    strings.bk_toast_failed
                };
                page.running.remove(&name.to_lowercase());
                page.statuses
                    .insert(job.id, Status::Finished { stamp, failures });
                page.show_toast(ok, format!("{title} {name}"), cx);
                page.start_ready(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Só para um backup já criado.
    pub(super) fn render_run(
        &self,
        strings: &'static Strings,
        colors: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let entry = self.current()?;
        entry.saved.as_ref()?;
        let (id, changed) = (entry.id, entry.changed());

        let status = match self.statuses.get(&id) {
            None => Vec::new(),
            Some(Status::Queued) => vec![div().child(strings.bk_run_queued)],
            Some(Status::Running) => vec![div().child(strings.bk_run_running)],
            Some(Status::Finished { stamp, failures }) if failures.is_empty() => {
                vec![div().child(format!("{}: {stamp}", strings.bk_run_done))]
            }
            Some(Status::Finished { failures, .. }) => {
                std::iter::once(strings.bk_run_failed.into())
                    .chain(failures.iter().cloned())
                    .map(|line: String| div().text_color(colors.warning).child(line))
                    .collect()
            }
        };
        let action = button(
            "backup-run",
            strings.bk_run_now,
            ButtonStyle::Primary,
            !changed && !self.busy(id),
            colors,
            cx.listener(move |this, _, _, cx| this.enqueue(id, true, cx)),
        );

        Some(
            card(
                strings.bk_run_title,
                // A cópia usa o que está salvo.
                changed.then_some(strings.bk_run_save_first),
                Some(action.into_any_element()),
                colors,
            )
            .children(
                (!status.is_empty()).then(|| div().flex().flex_col().gap(px(4.)).children(status)),
            ),
        )
    }
}
