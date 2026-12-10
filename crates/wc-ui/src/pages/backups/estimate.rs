//! Calcula, fora da thread da interface, o tamanho e a velocidade dos destinos.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui::{AppContext as _, Context};
use wc_core::backups::measure::{self, Size};

use super::BackupsPage;
use crate::i18n::Strings;

/// A soma do que está em `sources`.
pub(super) struct Scan {
    pub sources: Vec<PathBuf>,
    /// `None` enquanto a soma não termina.
    pub size: Option<Size>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Scan {
    fn drop(&mut self) {
        // Uma soma que ninguém mais espera é interrompida.
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Speed {
    Measuring,
    /// Bytes por segundo.
    Known(f64),
    Failed,
}

impl BackupsPage {
    /// Inicia o que falta medir para o item escolhido. Sem nada a copiar, o
    /// destino não é tocado.
    pub(super) fn measure(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.current().map(|entry| entry.draft.clone()) else {
            return;
        };
        if draft.sources.is_empty() {
            self.scan = None;
            return;
        }
        if self.scan.as_ref().map(|scan| &scan.sources) != Some(&draft.sources) {
            self.start_scan(draft.sources, cx);
        }
        for destination in draft.destinations {
            if !self.speeds.contains_key(&destination) {
                self.start_speed_test(destination, cx);
            }
        }
    }

    fn start_scan(&mut self, sources: Vec<PathBuf>, cx: &mut Context<Self>) {
        let cancel = Arc::new(AtomicBool::new(false));
        let task = cx.background_spawn({
            let (sources, cancel) = (sources.clone(), Arc::clone(&cancel));
            async move { measure::scan(&sources, &cancel) }
        });
        self.scan = Some(Scan {
            sources,
            size: None,
            cancel: Arc::clone(&cancel),
        });
        cx.spawn(async move |page, cx| {
            let Some(size) = task.await else { return };
            // Falha apenas se a página já foi destruída.
            let _ = page.update(cx, |page, cx| {
                if let Some(scan) = &mut page.scan
                    && Arc::ptr_eq(&scan.cancel, &cancel)
                {
                    scan.size = Some(size);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start_speed_test(&mut self, destination: PathBuf, cx: &mut Context<Self>) {
        self.speeds.insert(destination.clone(), Speed::Measuring);
        let task = cx.background_spawn({
            let destination = destination.clone();
            async move { measure::write_speed(&destination) }
        });
        cx.spawn(async move |page, cx| {
            let speed = match task.await {
                Ok(speed) => Speed::Known(speed),
                Err(error) => {
                    wc_core::log!("não foi possível medir o destino: {error}");
                    Speed::Failed
                }
            };
            // Falha apenas se a página já foi destruída.
            let _ = page.update(cx, |page, cx| {
                page.speeds.insert(destination, speed);
                cx.notify();
            });
        })
        .detach();
    }
}

pub(super) fn format_duration(duration: Duration, strings: &'static Strings) -> String {
    if duration < Duration::from_secs(1) {
        return strings.bk_estimate_under_second.to_owned();
    }
    let seconds = duration.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("≈ {hours} h {minutes} min")
    } else if minutes > 0 {
        format!("≈ {minutes} min {seconds} s")
    } else {
        format!("≈ {seconds} s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;

    #[test]
    fn times_are_readable() {
        let strings = Language::English.strings();
        let time = |seconds| format_duration(Duration::from_secs(seconds), strings);
        assert_eq!(time(0), "under 1 s");
        assert_eq!(time(45), "≈ 45 s");
        assert_eq!(time(200), "≈ 3 min 20 s");
        assert_eq!(time(3900), "≈ 1 h 5 min");
    }
}
