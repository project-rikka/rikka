/// Whose lock it is: the open file it was asked for on, and the key given then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holder {
    pub file: u64,
    pub key: u32,
}

/// A lock on the bytes of a file from `start` to before `end`.
#[derive(Clone, Copy, Debug)]
pub struct RangeLock {
    pub holder: Holder,
    pub start: u64,
    pub end: u64,
    pub is_exclusive: bool,
}

impl RangeLock {
    fn overlaps(&self, start: u64, end: u64) -> bool {
        self.start < end && start < self.end
    }

    fn excludes(&self, wanted: &Self) -> bool {
        self.overlaps(wanted.start, wanted.end)
            && (wanted.is_exclusive || self.is_exclusive && self.holder != wanted.holder)
    }
}

/// The locks held on the bytes of a file.
#[derive(Debug, Default)]
pub struct RangeLocks(Vec<RangeLock>);

impl RangeLocks {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether a lock can be held beside the others. A holder may share what it
    /// has locked exclusively, so that it can give up the one for the other.
    #[must_use]
    pub fn admits(&self, wanted: &RangeLock) -> bool {
        !self.0.iter().any(|known| known.excludes(wanted))
    }

    pub fn add(&mut self, lock: RangeLock) {
        self.0.push(lock);
    }

    /// Gives up one lock on exactly these bytes, the exclusive one before those
    /// that are shared, and tells whether there was any.
    pub fn release(&mut self, holder: Holder, start: u64, end: u64) -> bool {
        let fits = |lock: &RangeLock| (lock.holder, lock.start, lock.end) == (holder, start, end);
        let exclusive = { self.0.iter() }.position(|lock| fits(lock) && lock.is_exclusive);
        let found = exclusive.or_else(|| self.0.iter().position(fits));
        found.map(|at| self.0.remove(at)).is_some()
    }

    /// Gives up every lock of an open file and tells how many there were.
    pub fn release_all(&mut self, file: u64) -> usize {
        let before = self.0.len();
        self.0.retain(|lock| lock.holder.file != file);
        before - self.0.len()
    }

    /// Whether an open file is kept from reading or writing these bytes.
    #[must_use]
    pub fn bars(&self, file: u64, start: u64, end: u64, writes: bool) -> bool {
        self.0.iter().any(|lock| {
            lock.overlaps(start, end)
                && if lock.is_exclusive {
                    lock.holder.file != file
                } else {
                    writes
                }
        })
    }
}
