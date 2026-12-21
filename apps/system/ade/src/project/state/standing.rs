use ade_thread::{Summary, Thread, Unseen};

use crate::project::runner::Runner;
use crate::project::sidebar::{Line, Standing};

use super::Project;

impl Project {
    pub(in crate::project) fn lines(&self) -> Option<Vec<Line<'_>>> {
        if !*self.loaded {
            return None;
        }
        Some(
            self.threads
                .listed()
                .iter()
                .map(|summary| Line {
                    thread: summary,
                    standing: self.standing_of(summary),
                })
                .collect(),
        )
    }

    pub(in crate::project) fn line(&self, thread: &str) -> Option<Line<'_>> {
        if !*self.loaded {
            return None;
        }
        let summary = self.threads.summary(thread)?;
        Some(Line {
            thread: summary,
            standing: self.standing_of(summary),
        })
    }

    pub(in crate::project) fn standing(&self) -> Standing {
        self.threads
            .listed()
            .iter()
            .map(|summary| self.standing_of(summary))
            .max()
            .unwrap_or_default()
    }

    pub(super) fn is_occupied(&self) -> bool {
        self.runners.iter().any(|(thread, runner)| {
            runner.is_occupied()
                || runner.is_busy()
                || runner.asking().is_some()
                || self.cut_short.contains(thread)
        })
    }

    pub(crate) fn set_visible(&mut self, visible: bool) {
        self.visible.set(visible);
    }

    pub(super) fn see(&mut self) {
        let unseen = self.thread_of(&self.open).and_then(Thread::unseen);
        if unseen.is_some() && *self.visible {
            let open = self.open.to_string();
            self.unmark(&open);
        }
    }

    pub(super) fn note(&mut self, thread: &str, unseen: Unseen) {
        if self.is_seen(thread) {
            return;
        }
        let marked = self
            .thread_of(thread)
            .and_then(Thread::unseen)
            .max(Some(unseen));
        self.mark(thread, marked);
    }

    pub(super) fn unmark(&mut self, thread: &str) {
        self.mark(thread, None);
    }

    pub(super) fn is_working(&self, thread: &str) -> bool {
        self.runners.get(thread).is_some_and(Runner::is_busy) || self.cut_short.contains(thread)
    }

    pub(super) fn concluded(&mut self, thread: &str, was_working: bool) {
        if was_working && !self.is_working(thread) {
            self.note(thread, Unseen::Finished);
        }
    }

    fn standing_of(&self, summary: &Summary) -> Standing {
        let id = summary.id();
        let runner = self.runners.get(id);
        let failing = self
            .error_message
            .as_ref()
            .is_some_and(|error_message| error_message.thread.as_deref() == Some(id));
        let resting = match runner.is_some_and(Runner::runs_commands) {
            true => Standing::Commands,
            false => Standing::Settled,
        };
        match () {
            _ if runner.and_then(Runner::asking).is_some() => Standing::Asking,
            _ if self.is_working(id) => Standing::Working,
            _ if failing => Standing::Failed,
            _ if self.is_seen(id) => resting,
            _ => Standing::from(summary.unseen()).max(resting),
        }
    }

    fn is_seen(&self, thread: &str) -> bool {
        *self.visible && *self.open == thread
    }

    fn mark(&mut self, thread: &str, unseen: Option<Unseen>) {
        if self
            .thread_of(thread)
            .is_none_or(|held| held.unseen() == unseen)
        {
            return;
        }
        if let Some(held) = self.thread_mut_of(thread) {
            held.set_unseen(unseen);
        }
        self.keep(thread);
    }
}
