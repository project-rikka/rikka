use std::ops::Range;
use std::sync::Arc;

use rikka_nt_shared::Mutex;

use super::runs::Runs;

#[derive(Debug)]
pub(crate) struct Commitment(Mutex<Runs<bool>>);

impl Commitment {
    pub(crate) fn none_of(len: usize) -> Self {
        Self(Mutex::new(Runs::new(0..len, false)))
    }

    pub(crate) fn commit(&self, range: Range<usize>) {
        self.0.lock().set(range, true);
    }
}

#[derive(Clone, Debug)]
pub(super) struct Promise {
    commitment: Arc<Commitment>,
    section_base: usize,
}

impl Promise {
    pub(super) fn new(commitment: &Arc<Commitment>, view_base: usize, offset: u64) -> Self {
        Self {
            commitment: commitment.clone(),
            section_base: view_base.wrapping_sub(offset as usize),
        }
    }

    fn within_section(&self, range: &Range<usize>) -> Range<usize> {
        range.start.wrapping_sub(self.section_base)..range.end.wrapping_sub(self.section_base)
    }

    pub(super) fn commit(&self, range: &Range<usize>) {
        self.commitment.commit(self.within_section(range));
    }

    pub(super) fn runs_within(&self, range: &Range<usize>) -> Vec<(Range<usize>, bool)> {
        let runs = self.commitment.0.lock();
        runs.within(self.within_section(range))
            .map(|(run, is_committed)| {
                let start = run.start.wrapping_add(self.section_base);
                (start..start + run.len(), is_committed)
            })
            .collect()
    }
}
