use std::cell::Cell;

use super::queue::{Queue, Queued};
use super::{Filter, Message};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Left,
    Seen,
    Taken,
}

pub(crate) struct Offer<'a> {
    queue: &'a Queue,
    filter: &'a Filter,
    removes: bool,
    queued: &'a Queued,
    is_taken: Cell<bool>,
}

impl<'a> Offer<'a> {
    pub(super) fn new(
        queue: &'a Queue,
        filter: &'a Filter,
        removes: bool,
        queued: &'a Queued,
    ) -> Self {
        Self {
            queue,
            filter,
            removes,
            queued,
            is_taken: Cell::new(false),
        }
    }

    pub(crate) fn time(&self) -> u32 {
        self.queued.time
    }

    pub(super) fn is_taken(&self) -> bool {
        self.is_taken.get()
    }

    pub(crate) fn weigh(&self, message: &Message) -> Verdict {
        if !self.filter.accepts(message) {
            Verdict::Left
        } else if !self.removes {
            Verdict::Seen
        } else if self.take() {
            Verdict::Taken
        } else {
            Verdict::Left
        }
    }

    pub(crate) fn take(&self) -> bool {
        let is_taken = self.queue.take_queued(self.queued.serial);
        self.is_taken.set(is_taken);
        is_taken
    }
}
