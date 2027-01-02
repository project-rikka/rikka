use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rikka_nt_abi::NtStatus;
use rikka_nt_files::{Holder, RangeLock, RangeLocks};
use rikka_nt_shared::Mutex;

use super::caching::{Cache, Wish};
use crate::io::{Progress, Request};
use crate::session::Session;
use crate::thread;

pub(crate) type Identity = (u64, u64);

const READS: u32 = 0x1;
const WRITES: u32 = 0x2;
const DELETES: u32 = 0x4;
const READ_RIGHTS: u32 = 0x0001 | 0x0020 | 0x8000_0000 | 0x2000_0000 | 0x1000_0000;
const WRITE_RIGHTS: u32 = 0x0002 | 0x0004 | 0x4000_0000 | 0x1000_0000;
const DELETE_RIGHTS: u32 = 0x1_0000 | 0x1000_0000;

#[derive(Clone, Copy, Debug)]
struct Use {
    number: u64,
    process: u64,
    does: u32,
    allows: u32,
}

#[derive(Debug)]
struct Wanted {
    lock: RangeLock,
    request: Arc<Request>,
}

#[derive(Debug, Default)]
struct Shared {
    uses: Vec<Use>,
    locks: RangeLocks,
    wanted: VecDeque<Wanted>,
    caches: Vec<Cache>,
    is_leaving: bool,
}

impl Shared {
    fn add_lock(&mut self, lock: RangeLock) {
        self.locks.add(lock);
        let lock_count = &Session::current().open_files.lock_count;
        lock_count.fetch_add(1, Ordering::Release);
    }

    fn grant(&mut self) -> Vec<Arc<Request>> {
        let mut granted = Vec::new();
        for wanted in std::mem::take(&mut self.wanted) {
            if !self.locks.admits(&wanted.lock) {
                self.wanted.push_back(wanted);
            } else if wanted.request.claim() {
                self.add_lock(wanted.lock);
                granted.push(wanted.request);
            }
        }
        granted
    }
}

fn complete_all(requests: impl IntoIterator<Item = Arc<Request>>, status: NtStatus) {
    for request in requests {
        request.complete(status, &[]);
    }
}

#[derive(Debug, Default)]
pub(crate) struct OpenFiles {
    files: Mutex<(u64, HashMap<Identity, Shared>)>,
    lock_count: AtomicUsize,
}

#[derive(Debug)]
pub(crate) struct Opened {
    identity: Identity,
    number: u64,
}

fn does(access: u32) -> u32 {
    [
        (READ_RIGHTS, READS),
        (WRITE_RIGHTS, WRITES),
        (DELETE_RIGHTS, DELETES),
    ]
    .into_iter()
    .filter(|(rights, _)| access & rights != 0)
    .fold(0, |all, (_, does)| all | does)
}

impl OpenFiles {
    pub(crate) fn open(
        &self,
        identity: Identity,
        access: u32,
        sharing: u32,
    ) -> Result<Opened, NtStatus> {
        let wanted = Use {
            number: 0,
            process: thread::process_identifier(),
            does: does(access),
            allows: sharing,
        };
        let mut guard = self.files.lock();
        let (next, files) = &mut *guard;
        let shared = files.entry(identity).or_default();
        if shared.is_leaving {
            return Err(NtStatus::DELETE_PENDING);
        }
        let is_refused = shared.uses.iter().any(|known| {
            known.does & !wanted.allows != 0 && wanted.does != 0
                || wanted.does & !known.allows != 0 && known.does != 0
        });
        if is_refused {
            return Err(NtStatus::SHARING_VIOLATION);
        }
        *next += 1;
        shared.uses.push(Use {
            number: *next,
            ..wanted
        });
        let opened = Opened {
            identity,
            number: *next,
        };
        let caches = if wanted.does & WRITES == 0 {
            Vec::new()
        } else {
            std::mem::take(&mut shared.caches)
        };
        drop(guard);
        for cache in caches {
            cache.end(access, sharing);
        }
        Ok(opened)
    }
}

impl OpenFiles {
    fn note_freed(&self, count: usize) {
        self.lock_count.fetch_sub(count, Ordering::Release);
    }

    pub(crate) fn processes(&self, identity: Identity) -> BTreeSet<u64> {
        let files = self.files.lock();
        let shared = files.1.get(&identity);
        shared
            .into_iter()
            .flat_map(|shared| shared.uses.iter().map(|known| known.process))
            .collect()
    }

    pub(crate) fn gives_up(&self, identity: Identity, may_stay_open: bool) -> bool {
        let files = self.files.lock();
        files.1.get(&identity).is_none_or(|shared| {
            shared
                .uses
                .iter()
                .all(|known| known.does == 0 || may_stay_open && known.allows & DELETES != 0)
        })
    }
}

impl Opened {
    fn with<T>(&self, with: impl FnOnce(&mut Shared) -> T) -> Option<T> {
        let mut files = Session::current().open_files.files.lock();
        files.1.get_mut(&self.identity).map(with)
    }

    fn holder(&self, key: u32) -> Holder {
        Holder {
            file: self.number,
            key,
        }
    }

    pub(crate) fn remember(&self, wish: Wish, request: &Arc<Request>) -> Result<(), NtStatus> {
        self.with(|shared| {
            let is_changing = shared
                .uses
                .iter()
                .any(|known| known.does & WRITES != 0 && known.number != self.number);
            if is_changing || !shared.locks.is_empty() {
                return Err(NtStatus::OPLOCK_NOT_GRANTED);
            }
            request.defer();
            shared.caches.push(Cache::new(self.number, wish, request));
            Ok(())
        })
        .unwrap_or(Err(NtStatus::OPLOCK_NOT_GRANTED))
    }

    pub(crate) fn lock(
        &self,
        start: u64,
        len: u64,
        key: u32,
        is_exclusive: bool,
        waits: bool,
        request: &Arc<Request>,
    ) -> Result<Progress, NtStatus> {
        let lock = RangeLock {
            holder: self.holder(key),
            start,
            end: start.saturating_add(len),
            is_exclusive,
        };
        self.with(|shared| {
            if shared.locks.admits(&lock) {
                shared.add_lock(lock);
                return Ok(Progress::Moved(0));
            }
            if !waits {
                return Err(NtStatus::LOCK_NOT_GRANTED);
            }
            request.defer();
            let request = request.clone();
            shared.wanted.push_back(Wanted { lock, request });
            Ok(Progress::Pending)
        })
        .unwrap_or(Ok(Progress::Moved(0)))
    }

    pub(crate) fn unlock(&self, start: u64, len: u64, key: u32) -> Result<(), NtStatus> {
        let end = start.saturating_add(len);
        let granted = self.with(|shared| {
            if !shared.locks.release(self.holder(key), start, end) {
                return Err(NtStatus::RANGE_NOT_LOCKED);
            }
            Session::current().open_files.note_freed(1);
            Ok(shared.grant())
        });
        complete_all(
            granted.transpose()?.into_iter().flatten(),
            NtStatus::SUCCESS,
        );
        Ok(())
    }

    pub(crate) fn is_locked_out(&self, start: u64, len: u64, writes: bool) -> bool {
        let lock_count = &Session::current().open_files.lock_count;
        if lock_count.load(Ordering::Acquire) == 0 {
            return false;
        }
        let end = start.saturating_add(len);
        self.with(|shared| shared.locks.bars(self.number, start, end, writes))
            .unwrap_or(false)
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        let open_files = &Session::current().open_files;
        let mut files = open_files.files.lock();
        let Some(shared) = files.1.get_mut(&self.identity) else {
            return;
        };
        shared.uses.retain(|known| known.number != self.number);
        open_files.note_freed(shared.locks.release_all(self.number));
        let is_own = |cache: &mut Cache| cache.owner == self.number;
        let forgotten: Vec<_> = shared.caches.extract_if(.., is_own).collect();
        let (own, others) = std::mem::take(&mut shared.wanted)
            .into_iter()
            .partition::<VecDeque<_>, _>(|wanted| wanted.lock.holder.file == self.number);
        shared.wanted = others;
        let granted = shared.grant();
        if shared.uses.is_empty() {
            files.1.remove(&self.identity);
        }
        drop(files);
        drop(forgotten);
        let left = own.into_iter().map(|wanted| wanted.request);
        complete_all(
            left.filter(|request| request.claim()),
            NtStatus::RANGE_NOT_LOCKED,
        );
        complete_all(granted, NtStatus::SUCCESS);
    }
}
