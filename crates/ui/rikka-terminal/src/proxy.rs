use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use alacritty_terminal::event::{Event, EventListener};
use rikka_sync::Mutex;
use rikka_ui::Watchers;

use crate::question::Question;
use crate::report::Report;

#[derive(Clone)]
pub(crate) struct Proxy {
    report: Arc<dyn Fn(Report) + Send + Sync>,
    raised: Arc<Mutex<Raised>>,
    generation: Arc<AtomicU64>,
    watchers: Watchers,
}

#[derive(Default)]
struct Raised {
    questions: Vec<Question>,
    title: Option<Report>,
}

impl Proxy {
    pub(crate) fn new(
        report: impl Fn(Report) + Send + Sync + 'static,
        generation: Arc<AtomicU64>,
        watchers: Watchers,
    ) -> Self {
        Self {
            report: Arc::new(report),
            raised: Arc::default(),
            generation,
            watchers,
        }
    }

    pub(crate) fn take_questions(&self) -> Vec<Question> {
        std::mem::take(&mut self.raised.lock().questions)
    }

    pub(crate) fn announce_title(&self) {
        let title = self.raised.lock().title.take();
        if let Some(title) = title {
            (self.report)(title);
        }
    }
}

impl EventListener for Proxy {
    fn send_event(&self, event: Event) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        match event {
            Event::Title(title) => self.raised.lock().title = Some(Report::Title(title)),
            Event::ResetTitle => self.raised.lock().title = Some(Report::ResetTitle),
            Event::Exit | Event::ChildExit(_) => (self.report)(Report::Exited),
            Event::PtyWrite(text) => self.raised.lock().questions.push(Question::Status(text)),
            Event::ColorRequest(index, format) => self
                .raised
                .lock()
                .questions
                .push(Question::Color { index, format }),
            Event::TextAreaSizeRequest(format) => self
                .raised
                .lock()
                .questions
                .push(Question::TextArea(format)),
            Event::Wakeup
            | Event::MouseCursorDirty
            | Event::CursorBlinkingChange
            | Event::Bell
            | Event::ClipboardStore(..)
            | Event::ClipboardLoad(..) => self.watchers.repaint(),
        }
    }
}

impl std::fmt::Debug for Proxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Proxy").finish_non_exhaustive()
    }
}
