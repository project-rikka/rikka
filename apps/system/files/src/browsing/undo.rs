use std::rc::Rc;

use files_undo::Reversal;
use files_vfs::Outcome;
use rikka_file_operations::TaskKind;

use crate::services::SharedServices;

#[derive(Debug)]
pub(crate) enum Journal {
    Record(TaskKind),
    Reverse(Reversing),
}

pub(crate) struct Reversing {
    shared: Rc<SharedServices>,
    reversal: Option<Reversal>,
    tab: u64,
}

impl Reversing {
    pub(crate) fn new(shared: Rc<SharedServices>, reversal: Reversal, tab: u64) -> Self {
        Self {
            shared,
            reversal: Some(reversal),
            tab,
        }
    }

    pub(crate) fn tab(&self) -> u64 {
        self.tab
    }

    pub(crate) fn finish(mut self, outcome: &Outcome) {
        if let Some(reversal) = self.reversal.take() {
            self.shared.history.borrow_mut().finish(reversal, outcome);
        }
    }
}

impl Drop for Reversing {
    fn drop(&mut self) {
        if let Some(reversal) = self.reversal.take() {
            self.shared.history.borrow_mut().abandon(reversal);
        }
    }
}

impl std::fmt::Debug for Reversing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reversing")
            .field("reversal", &self.reversal)
            .field("tab", &self.tab)
            .finish_non_exhaustive()
    }
}
