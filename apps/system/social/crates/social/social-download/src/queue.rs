use std::path::PathBuf;

use rikka_types::CancelToken;

const GRAIN: f32 = 0.005;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Preparing,
    Saving(f32),
    Saved(PathBuf),
    Failed(String),
    Cancelled,
}

impl Status {
    #[must_use]
    pub fn is_active(&self) -> bool {
        matches!(self, Status::Preparing | Status::Saving(_))
    }
}

#[derive(Clone, Debug)]
pub struct Entry<T> {
    pub id: u64,
    pub subject: T,
    pub status: Status,
    cancel: CancelToken,
}

impl<T> Entry<T> {
    #[must_use]
    pub fn cancel_token(&self) -> &CancelToken {
        &self.cancel
    }
}

impl<T> PartialEq for Entry<T> {
    fn eq(&self, other: &Entry<T>) -> bool {
        self.id == other.id && self.status == other.status
    }
}

#[derive(Debug)]
pub struct Queue<T> {
    entries: Vec<Entry<T>>,
    next: u64,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Queue {
            entries: Vec::new(),
            next: 0,
        }
    }
}

impl<T> Queue<T> {
    #[must_use]
    pub fn entries(&self) -> &[Entry<T>] {
        &self.entries
    }

    pub fn begin(&mut self, subject: T) -> (u64, CancelToken) {
        let id = self.next;
        self.next += 1;
        let cancel = CancelToken::new();
        self.entries.insert(
            0,
            Entry {
                id,
                subject,
                status: Status::Preparing,
                cancel: cancel.clone(),
            },
        );
        (id, cancel)
    }

    #[must_use]
    pub fn get(&self, id: u64) -> Option<&Entry<T>> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    #[must_use]
    pub fn active(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.status.is_active())
            .count()
    }

    pub fn start_saving(&mut self, id: u64) -> Option<&T> {
        let entry = self.entry_mut(id)?;
        if entry.cancel.is_cancelled() {
            entry.status = Status::Cancelled;
            return None;
        }
        entry.status = Status::Saving(0.0);
        Some(&entry.subject)
    }

    pub fn advance(&mut self, id: u64, fraction: f32) {
        if let Some(entry) = self.entry_mut(id)
            && matches!(entry.status, Status::Saving(_))
        {
            entry.status = Status::Saving(fraction);
        }
    }

    pub fn finish(&mut self, id: u64, path: PathBuf) {
        self.set(id, Status::Saved(path));
    }

    pub fn fail(&mut self, id: u64, reason: String) {
        self.set(id, Status::Failed(reason));
    }

    pub fn cancel(&mut self, id: u64) {
        if let Some(entry) = self.entry_mut(id) {
            entry.cancel.cancel();
            entry.status = Status::Cancelled;
        }
    }

    pub fn cancel_all(&self) {
        for entry in self.entries.iter().filter(|entry| entry.status.is_active()) {
            entry.cancel.cancel();
        }
    }

    pub fn forget(&mut self, id: u64) {
        self.entries
            .retain(|entry| entry.id != id || entry.status.is_active());
    }

    fn set(&mut self, id: u64, status: Status) {
        if let Some(entry) = self.entry_mut(id) {
            entry.status = status;
        }
    }

    fn entry_mut(&mut self, id: u64) -> Option<&mut Entry<T>> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }
}

pub fn report_steps(mut report: impl FnMut(f32)) -> impl FnMut(f32) {
    let mut shown = 0.0;
    move |fraction| {
        if fraction - shown >= GRAIN {
            shown = fraction;
            report(fraction);
        }
    }
}
