use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::os::fd::BorrowedFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_nt_abi::NtStatus;
use rikka_nt_abi::memory::{
    ALLOCATION_GRANULARITY, HIGHEST_USER_ADDRESS, LOWEST_USER_ADDRESS, MEM_IMAGE, MEM_MAPPED,
    MEM_PRIVATE, PAGE_SIZE,
};
use rikka_nt_shared::{Mutex, MutexGuard};
use rustix::io::Errno;
use rustix::mm::{Advice, MapFlags, MprotectFlags, ProtFlags};

use super::commitment::{Commitment, Promise};
use super::protection::Protect;
use super::runs::Runs;
use super::watch;
use crate::drivers;
use crate::thread::UserStack;

const PRIVATE_ARENA: Range<usize> = 0x0100_0000_0000..0x4000_0000_0000;
const STACK_GUARD_LEN: usize = PAGE_SIZE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Reserved,
    Committed(Protect),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Private,
    Mapped,
    Image,
}

impl Kind {
    pub(crate) fn code(self) -> u32 {
        match self {
            Self::Private => MEM_PRIVATE,
            Self::Mapped => MEM_MAPPED,
            Self::Image => MEM_IMAGE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    Read,
    Write,
    Execute,
}

impl Access {
    pub(crate) fn code(self) -> u64 {
        match self {
            Self::Read => 0,
            Self::Write => 1,
            Self::Execute => 8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Resolved,
    Guard,
    StackOverflow,
    Violation,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Placement {
    At(usize),
    Replace(usize),
    Anywhere { bounds: Bounds, top_down: bool },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Bounds {
    pub(crate) lowest: usize,
    pub(crate) highest: usize,
    pub(crate) alignment: usize,
    pub(crate) is_wide: bool,
}

impl Bounds {
    pub(crate) const NONE: Self = Self::up_to(HIGHEST_USER_ADDRESS);

    pub(crate) const fn up_to(highest: usize) -> Self {
        Self {
            lowest: LOWEST_USER_ADDRESS,
            highest,
            alignment: ALLOCATION_GRANULARITY,
            is_wide: false,
        }
    }
}

impl Placement {
    pub(crate) const ANYWHERE: Self = Self::Anywhere {
        bounds: Bounds::NONE,
        top_down: false,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Reservation {
    #[default]
    Memory,
    WatchedMemory,
    Placeholder,
}

#[derive(Clone, Debug)]
struct Region {
    end: usize,
    kind: Kind,
    protect: Protect,
    pages: Runs<Page>,
    file: Option<Box<Path>>,
    reservation: Reservation,
    promise: Option<Promise>,
}

impl Region {
    fn reserved(range: Range<usize>, kind: Kind, protect: Protect) -> Self {
        Self {
            end: range.end,
            kind,
            protect,
            pages: Runs::new(range, Page::Reserved),
            file: None,
            reservation: Reservation::Memory,
            promise: None,
        }
    }

    fn seen_within(&self, range: Range<usize>) -> Vec<(Range<usize>, Page)> {
        let mut seen: Vec<(Range<usize>, Page)> = Vec::new();
        for (run, page) in self.pages.within(range) {
            let parts = match &self.promise {
                Some(promise) if page == Page::Reserved => promise.runs_within(&run),
                _ => vec![(run, false)],
            };
            for (part, is_committed) in parts {
                let page = if is_committed {
                    Page::Committed(self.protect)
                } else {
                    page
                };
                match seen.last_mut() {
                    Some((last, same)) if *same == page => last.end = part.end,
                    _ => seen.push((part, page)),
                }
            }
        }
        seen
    }

    fn seen_from(&self, page: usize) -> Option<(Range<usize>, Page)> {
        if self.promise.is_some() {
            return self.seen_within(page..self.end).into_iter().next();
        }
        let (run, value) = self.pages.run_at(page)?;
        Some((page..run.end, value))
    }

    fn follow_section(&mut self, range: &Range<usize>, runs_data: bool) -> Result<(), NtStatus> {
        let Some(promise) = &self.promise else {
            return Ok(());
        };
        let reserved = self
            .pages
            .within(range.clone())
            .filter(|(_, page)| *page == Page::Reserved);
        let committed: Vec<_> = reserved
            .flat_map(|(run, _)| promise.runs_within(&run))
            .filter(|(_, is_committed)| *is_committed)
            .collect();
        for (run, _) in committed {
            protect(&run, self.protect.host_where(runs_data))?;
            self.pages.set(run, Page::Committed(self.protect));
        }
        Ok(())
    }

    fn private_within(&self, range: &Range<usize>) -> usize {
        if self.kind != Kind::Private {
            return 0;
        }
        self.pages
            .within(range.clone())
            .filter(|(_, page)| matches!(page, Page::Committed(_)))
            .map(|(run, _)| run.len())
            .sum()
    }

    fn set(&mut self, range: Range<usize>, page: Page) -> CommitChange {
        let before = self.private_within(&range);
        self.pages.set(range.clone(), page);
        CommitChange {
            before,
            after: self.private_within(&range),
        }
    }
}

#[derive(Clone, Copy, Debug)]
#[must_use]
struct CommitChange {
    before: usize,
    after: usize,
}

#[derive(Debug)]
pub(crate) enum Query {
    Free(Range<usize>),
    Used {
        allocation_base: usize,
        allocation_protect: Protect,
        kind: Kind,
        run: Range<usize>,
        page: Page,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Source<'a> {
    pub(crate) file: BorrowedFd<'a>,
    pub(crate) path: Option<&'a Path>,
    pub(crate) offset: u64,
    pub(crate) commitment: Option<&'a Arc<Commitment>>,
}

#[derive(Clone, Debug)]
pub(crate) struct MappedImage {
    pub(crate) base: usize,
    pub(crate) path: PathBuf,
}

#[derive(Clone, Debug)]
pub(crate) struct View {
    pub(crate) range: Range<usize>,
    pub(crate) protect: Protect,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Stack {
    pub(crate) allocation: usize,
    pub(crate) limit: usize,
    pub(crate) base: usize,
}

#[derive(Clone, Debug, Default)]
struct Regions {
    by_base: BTreeMap<usize, Region>,
    next_private: usize,
    highest: Option<usize>,
    committed: usize,
    shared: BTreeSet<usize>,
    runs_data: bool,
}

#[derive(Debug, Default)]
pub(crate) struct AddressSpace {
    regions: Mutex<Regions>,
}

fn page_floor(address: usize) -> usize {
    address & !(PAGE_SIZE - 1)
}

fn page_ceiling(address: usize) -> Option<usize> {
    address.checked_next_multiple_of(PAGE_SIZE)
}

fn translate(error: Errno) -> NtStatus {
    match error {
        Errno::EXIST => NtStatus::CONFLICTING_ADDRESSES,
        Errno::ACCESS | Errno::PERM => NtStatus::ACCESS_DENIED,
        Errno::INVAL => NtStatus::INVALID_PARAMETER,
        _ => NtStatus::NO_MEMORY,
    }
}

fn reserve(range: &Range<usize>) -> Result<(), Errno> {
    unsafe {
        rustix::mm::mmap_anonymous(
            range.start as *mut _,
            range.len(),
            ProtFlags::empty(),
            MapFlags::PRIVATE | MapFlags::NORESERVE | MapFlags::FIXED_NOREPLACE,
        )
    }
    .map(drop)
}

fn erase(range: &Range<usize>) -> Result<(), NtStatus> {
    unsafe {
        rustix::mm::mmap_anonymous(
            range.start as *mut _,
            range.len(),
            ProtFlags::empty(),
            MapFlags::PRIVATE | MapFlags::NORESERVE | MapFlags::FIXED,
        )
    }
    .map(drop)
    .map_err(translate)
}

fn protect(range: &Range<usize>, rights: ProtFlags) -> Result<(), NtStatus> {
    let rights = MprotectFlags::from_bits_retain(rights.bits());
    unsafe { rustix::mm::mprotect(range.start as *mut _, range.len(), rights) }.map_err(translate)
}

impl Regions {
    fn containing(&self, address: usize) -> Option<(usize, &Region)> {
        self.by_base
            .range(..=address)
            .next_back()
            .filter(|(_, region)| address < region.end)
            .map(|(&base, region)| (base, region))
    }

    fn containing_mut(&mut self, address: usize) -> Option<(usize, &mut Region)> {
        self.by_base
            .range_mut(..=address)
            .next_back()
            .filter(|(_, region)| address < region.end)
            .map(|(&base, region)| (base, region))
    }

    fn is_free(&self, range: &Range<usize>) -> bool {
        self.by_base
            .range(..range.end)
            .next_back()
            .is_none_or(|(_, region)| region.end <= range.start)
    }

    fn claim_at(&self, base: usize, len: usize) -> Result<Range<usize>, NtStatus> {
        let end = base.checked_add(len).ok_or(NtStatus::INVALID_PARAMETER)?;
        if base < LOWEST_USER_ADDRESS || end > HIGHEST_USER_ADDRESS + 1 {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        let range = base..end;
        if !self.is_free(&range) {
            return Err(NtStatus::CONFLICTING_ADDRESSES);
        }
        reserve(&range).map_err(translate)?;
        Ok(range)
    }

    fn replace(&mut self, base: usize, len: usize) -> Result<Range<usize>, NtStatus> {
        let is_kept = self.by_base.get(&base).is_some_and(|region| {
            region.reservation == Reservation::Placeholder && region.end - base == len
        });
        if !is_kept {
            return Err(NtStatus::CONFLICTING_ADDRESSES);
        }
        self.by_base.remove(&base);
        Ok(base..base + len)
    }

    fn claim_upward(
        &self,
        len: usize,
        Range { start, end }: Range<usize>,
        alignment: usize,
    ) -> Option<Range<usize>> {
        let mut at = start.next_multiple_of(alignment);
        while let Some(range) = at.checked_add(len).filter(|&to| to <= end).map(|to| at..to) {
            let blocking = self
                .by_base
                .range(..range.end)
                .next_back()
                .filter(|(_, region)| region.end > range.start);
            if let Some((_, region)) = blocking {
                at = region.end.next_multiple_of(alignment);
            } else if reserve(&range).is_ok() {
                return Some(range);
            } else {
                at += alignment;
            }
        }
        None
    }

    fn claim_downward(
        &self,
        len: usize,
        Range { start: lowest, end }: Range<usize>,
        alignment: usize,
    ) -> Option<Range<usize>> {
        let mut top = end;
        while let Some(start) = top
            .checked_sub(len)
            .map(|start| start & !(alignment - 1))
            .filter(|&start| start >= lowest)
        {
            let range = start..start + len;
            let blocking = self
                .by_base
                .range(..range.end)
                .next_back()
                .filter(|(_, region)| region.end > range.start);
            if let Some((&base, _)) = blocking {
                top = base;
            } else if reserve(&range).is_ok() {
                return Some(range);
            } else {
                top = start + len - 1;
            }
        }
        None
    }

    fn highest_within(&self, bounds: &Bounds, len: usize) -> usize {
        match self.highest {
            Some(limit) if !bounds.is_wide && len <= limit => bounds.highest.min(limit),
            _ => bounds.highest,
        }
    }

    fn claim(&mut self, len: usize, placement: Placement) -> Result<Range<usize>, NtStatus> {
        let (bounds, top_down) = match placement {
            Placement::At(base) => return self.claim_at(base, len),
            Placement::Replace(base) => return self.replace(base, len),
            Placement::Anywhere { bounds, top_down } => (bounds, top_down),
        };
        let highest = self.highest_within(&bounds, len);
        let Bounds {
            lowest, alignment, ..
        } = bounds;
        let allowed = lowest..highest + 1;
        let is_free_choice = lowest < PRIVATE_ARENA.start && highest >= PRIVATE_ARENA.end;
        if !is_free_choice {
            let found = if top_down {
                self.claim_downward(len, allowed, alignment)
            } else {
                self.claim_upward(len, allowed, alignment)
            };
            return found.ok_or(NtStatus::NO_MEMORY);
        }
        if top_down {
            return self
                .claim_downward(len, PRIVATE_ARENA, alignment)
                .ok_or(NtStatus::NO_MEMORY);
        }
        let from = self.next_private.max(PRIVATE_ARENA.start);
        let range = self
            .claim_upward(len, from..PRIVATE_ARENA.end, alignment)
            .or_else(|| self.claim_upward(len, PRIVATE_ARENA, alignment))
            .ok_or(NtStatus::NO_MEMORY)?;
        self.next_private = range.end;
        Ok(range)
    }

    fn insert(&mut self, range: Range<usize>, kind: Kind, protect: Protect) {
        let region = Region::reserved(range.clone(), kind, protect);
        self.by_base.insert(range.start, region);
    }

    fn keep(&mut self, range: Range<usize>) {
        let protect = Protect::NO_ACCESS;
        let region = Region {
            reservation: Reservation::Placeholder,
            ..Region::reserved(range.clone(), Kind::Private, protect)
        };
        self.by_base.insert(range.start, region);
    }

    fn split(&mut self, at: usize) {
        let Some((_, region)) = self.containing_mut(at) else {
            return;
        };
        let pages = region.pages.split_off(at);
        let rest = Region {
            end: region.end,
            kind: region.kind,
            protect: region.protect,
            pages,
            file: None,
            reservation: region.reservation,
            promise: region.promise.clone(),
        };
        region.end = at;
        self.by_base.insert(at, rest);
    }

    fn isolate(&mut self, range: &Range<usize>) {
        if !self.by_base.contains_key(&range.start) {
            self.split(range.start);
        }
        if !self.by_base.contains_key(&range.end) {
            self.split(range.end);
        }
    }

    fn commit(&mut self, range: Range<usize>, value: Protect) -> Result<(), NtStatus> {
        let runs_data = self.runs_data;
        let (_, region) = self
            .containing_mut(range.start)
            .ok_or(NtStatus::CONFLICTING_ADDRESSES)?;
        if range.end > region.end {
            return Err(NtStatus::CONFLICTING_ADDRESSES);
        }
        if region.reservation == Reservation::Placeholder {
            return Err(NtStatus::CONFLICTING_ADDRESSES);
        }
        protect(&range, value.host_where(runs_data))?;
        if region.reservation == Reservation::WatchedMemory {
            for (run, page) in region.pages.within(range.clone()) {
                if page == Page::Reserved {
                    watch::begin(&run)?;
                }
            }
        }
        if let Some(promise) = &region.promise {
            promise.commit(&range);
        }
        let change = region.set(range, Page::Committed(value));
        self.count(change);
        Ok(())
    }

    fn count(&mut self, CommitChange { before, after }: CommitChange) {
        self.committed = self.committed + after - before;
    }

    fn drop_within(&mut self, range: &Range<usize>) {
        self.isolate(range);
        if let Some(region) = self.by_base.remove(&range.start) {
            self.committed -= region.private_within(range);
        }
    }
}

impl Regions {
    fn take_shared(&mut self, range: &Range<usize>, is_gone: bool) -> bool {
        if self.shared.is_empty() {
            return false;
        }
        let found: Vec<_> = self.shared.range(range.clone()).copied().collect();
        if is_gone {
            for page in &found {
                self.shared.remove(page);
            }
        }
        !found.is_empty()
    }

    fn share(&mut self, page: usize, offset: u64, file: BorrowedFd<'_>) -> Result<(), NtStatus> {
        let range = page..page + PAGE_SIZE;
        let (_, region) = self.containing(page).ok_or(NtStatus::ACCESS_VIOLATION)?;
        let Some((_, Page::Committed(value))) = region.pages.run_at(page) else {
            return Err(NtStatus::ACCESS_VIOLATION);
        };
        if value.is_guard() || !value.allows(Access::Read) {
            return Err(NtStatus::ACCESS_VIOLATION);
        }
        let rights = value.host_where(self.runs_data);
        let was_seen_by_others = region.kind == Kind::Mapped && !value.is_copy_on_write();
        if was_seen_by_others {
            return Err(NtStatus::NOT_SUPPORTED);
        }
        unsafe {
            rustix::mm::mprotect(page as *mut _, PAGE_SIZE, MprotectFlags::READ)
                .map_err(translate)?;
            let bytes = std::slice::from_raw_parts(page as *const u8, PAGE_SIZE);
            let copied = rustix::io::pwrite(file, bytes, offset);
            if copied != Ok(PAGE_SIZE) {
                protect(&range, rights)?;
                return Err(NtStatus::ACCESS_VIOLATION);
            }
            let flags = MapFlags::SHARED | MapFlags::FIXED;
            rustix::mm::mmap(page as *mut _, PAGE_SIZE, rights, flags, file, offset)
                .map_err(translate)?;
        }
        self.shared.insert(page);
        Ok(())
    }
}

impl AddressSpace {
    pub(crate) fn share(&self, pages: &[(u64, u64)], file: BorrowedFd<'_>) -> usize {
        let mut regions = self.regions.lock();
        let share = |&&(page, offset): &&(u64, u64)| {
            let shared = regions.share(page as usize, offset, file);
            shared.is_ok()
        };
        pages.iter().take_while(share).count()
    }

    fn tell_drivers(mut regions: MutexGuard<'_, Regions>, range: &Range<usize>, is_gone: bool) {
        if regions.take_shared(range, is_gone) {
            drop(regions);
            drivers::forget_pages(range, is_gone);
        }
    }

    pub(crate) fn map_scattered(
        &self,
        places: &[u64],
        file: BorrowedFd<'_>,
    ) -> Result<usize, NtStatus> {
        let mut regions = self.regions.lock();
        let len = places.len() * PAGE_SIZE;
        let range = regions.claim(len, Placement::ANYWHERE)?;
        regions.insert(range.clone(), Kind::Mapped, Protect::READ_WRITE);
        let flags = MapFlags::SHARED | MapFlags::FIXED;
        let rights = Protect::READ_WRITE.host_where(regions.runs_data);
        for (page, &offset) in range.clone().step_by(PAGE_SIZE).zip(places) {
            let mapped =
                unsafe { rustix::mm::mmap(page as *mut _, PAGE_SIZE, rights, flags, file, offset) };
            if let Err(error) = mapped {
                regions.by_base.remove(&range.start);
                unsafe { rustix::mm::munmap(range.start as *mut _, range.len()) }
                    .map_err(translate)?;
                return Err(translate(error));
            }
        }
        if let Some(region) = regions.by_base.get_mut(&range.start) {
            let page = Page::Committed(Protect::READ_WRITE);
            region.pages.set(range.clone(), page);
        }
        regions.shared.extend(range.clone().step_by(PAGE_SIZE));
        Ok(range.start)
    }

    pub(crate) fn duplicate(&self) -> Self {
        Self {
            regions: Mutex::new(self.regions.lock().clone()),
        }
    }

    pub(crate) fn confine(&self, highest: usize) {
        self.regions.lock().highest = Some(highest);
    }

    pub(crate) fn let_data_run(&self) {
        self.regions.lock().runs_data = true;
    }

    pub(crate) fn highest_within(&self, bounds: &Bounds, len: usize) -> usize {
        self.regions.lock().highest_within(bounds, len)
    }

    pub(crate) fn reserve(
        &self,
        len: usize,
        placement: Placement,
        value: Protect,
        reservation: Reservation,
    ) -> Result<Range<usize>, NtStatus> {
        let len = page_ceiling(len)
            .filter(|len| *len != 0)
            .ok_or(NtStatus::INVALID_PARAMETER)?;
        let placement = match placement {
            Placement::At(base) => Placement::At(base & !(ALLOCATION_GRANULARITY - 1)),
            anywhere => anywhere,
        };
        let mut regions = self.regions.lock();
        let range = regions.claim(len, placement)?;
        regions.insert(range.clone(), Kind::Private, value);
        if let Some(region) = regions.by_base.get_mut(&range.start) {
            region.reservation = reservation;
        }
        Ok(range)
    }

    pub(crate) fn commit(&self, range: Range<usize>, value: Protect) -> Result<(), NtStatus> {
        self.regions.lock().commit(range, value)
    }

    pub(crate) fn allocate(
        &self,
        len: usize,
        placement: Placement,
        value: Protect,
    ) -> Result<Range<usize>, NtStatus> {
        self.allocate_for(len, placement, value, Reservation::Memory)
    }

    pub(crate) fn allocate_for(
        &self,
        len: usize,
        placement: Placement,
        value: Protect,
        reservation: Reservation,
    ) -> Result<Range<usize>, NtStatus> {
        let range = self.reserve(len, placement, value, reservation)?;
        self.commit(range.clone(), value)?;
        Ok(range)
    }

    pub(crate) fn decommit(&self, base: usize, len: usize) -> Result<Range<usize>, NtStatus> {
        let mut regions = self.regions.lock();
        let (start, region) = regions
            .containing_mut(base)
            .ok_or(NtStatus::MEMORY_NOT_ALLOCATED)?;
        if region.kind != Kind::Private {
            return Err(NtStatus::UNABLE_TO_FREE_VM);
        }
        let range = if len == 0 {
            if base != start {
                return Err(NtStatus::UNABLE_TO_FREE_VM);
            }
            start..region.end
        } else {
            page_floor(base)..page_ceiling(base + len).ok_or(NtStatus::INVALID_PARAMETER)?
        };
        if range.end > region.end {
            return Err(NtStatus::UNABLE_TO_FREE_VM);
        }
        erase(&range)?;
        let change = region.set(range.clone(), Page::Reserved);
        regions.count(change);
        Self::tell_drivers(regions, &range, true);
        Ok(range)
    }

    pub(crate) fn release(&self, base: usize, len: usize) -> Result<Range<usize>, NtStatus> {
        let mut regions = self.regions.lock();
        let (start, region) = regions
            .containing(base)
            .ok_or(NtStatus::MEMORY_NOT_ALLOCATED)?;
        if region.kind != Kind::Private {
            return Err(NtStatus::UNABLE_TO_FREE_VM);
        }
        let region_end = region.end;
        let range = if len == 0 {
            if base != start {
                return Err(NtStatus::MEMORY_NOT_ALLOCATED);
            }
            start..region_end
        } else {
            page_floor(base)..page_ceiling(base + len).ok_or(NtStatus::INVALID_PARAMETER)?
        };
        if range.end > region_end {
            return Err(NtStatus::UNABLE_TO_FREE_VM);
        }
        unsafe { rustix::mm::munmap(range.start as *mut _, range.len()) }.map_err(translate)?;
        regions.drop_within(&range);
        Self::tell_drivers(regions, &range, true);
        Ok(range)
    }

    pub(crate) fn preserve(&self, base: usize, len: usize) -> Result<Range<usize>, NtStatus> {
        let end = base.checked_add(len).ok_or(NtStatus::INVALID_PARAMETER)?;
        let range = page_floor(base)..page_ceiling(end).ok_or(NtStatus::INVALID_PARAMETER)?;
        let mut regions = self.regions.lock();
        let (_, region) = regions
            .containing(range.start)
            .filter(|(_, region)| region.end >= range.end && !range.is_empty())
            .ok_or(NtStatus::CONFLICTING_ADDRESSES)?;
        if region.kind != Kind::Private {
            return Err(NtStatus::UNABLE_TO_FREE_VM);
        }
        erase(&range)?;
        regions.drop_within(&range);
        regions.keep(range.clone());
        Ok(range)
    }

    pub(crate) fn coalesce(&self, base: usize, len: usize) -> Result<Range<usize>, NtStatus> {
        let range = base..base.checked_add(len).ok_or(NtStatus::INVALID_PARAMETER)?;
        let mut regions = self.regions.lock();
        let mut at = range.start;
        while at < range.end {
            at = regions
                .by_base
                .get(&at)
                .filter(|region| region.reservation == Reservation::Placeholder)
                .map(|region| region.end)
                .ok_or(NtStatus::CONFLICTING_ADDRESSES)?;
        }
        if at != range.end {
            return Err(NtStatus::CONFLICTING_ADDRESSES);
        }
        let parts = regions.by_base.range(range.clone()).map(|(&base, _)| base);
        for part in parts.collect::<Vec<_>>() {
            regions.by_base.remove(&part);
        }
        regions.keep(range.clone());
        Ok(range)
    }

    pub(crate) fn written(
        &self,
        base: usize,
        len: usize,
        limit: usize,
        resets: bool,
    ) -> Result<Vec<usize>, NtStatus> {
        let range = self.watched(base, len)?;
        watch::written(&range, limit, resets)
    }

    pub(crate) fn forget_writes(&self, base: usize, len: usize) -> Result<(), NtStatus> {
        watch::forget(&self.watched(base, len)?)
    }

    fn watched(&self, base: usize, len: usize) -> Result<Range<usize>, NtStatus> {
        let end = base.checked_add(len).and_then(page_ceiling);
        let range = page_floor(base)..end.ok_or(NtStatus::INVALID_PARAMETER_3)?;
        self.regions
            .lock()
            .containing(range.start)
            .filter(|(_, region)| {
                region.end >= range.end && region.reservation == Reservation::WatchedMemory
            })
            .map(|_| range)
            .ok_or(NtStatus::INVALID_PARAMETER_1)
    }

    pub(crate) fn for_committed(
        &self,
        base: usize,
        len: usize,
        mut act: impl FnMut(Range<usize>) -> Result<(), Errno>,
    ) -> Result<Range<usize>, NtStatus> {
        let end = base.checked_add(len).and_then(page_ceiling);
        let range = page_floor(base)..end.ok_or(NtStatus::INVALID_PARAMETER_3)?;
        let mut regions = self.regions.lock();
        let runs_data = regions.runs_data;
        let (_, region) = regions
            .containing_mut(base)
            .filter(|(_, region)| region.end >= range.end)
            .ok_or(NtStatus::ACCESS_VIOLATION)?;
        region.follow_section(&range, runs_data)?;
        for (run, page) in region.pages.within(range.clone()) {
            if page == Page::Reserved {
                return Err(NtStatus::ACCESS_VIOLATION);
            }
            act(run).map_err(translate)?;
        }
        Ok(range)
    }

    pub(crate) fn protect(
        &self,
        base: usize,
        len: usize,
        value: Protect,
    ) -> Result<(Range<usize>, Protect), NtStatus> {
        let end = base.checked_add(len).and_then(page_ceiling);
        let range = page_floor(base)..end.ok_or(NtStatus::INVALID_PARAMETER)?;
        let mut regions = self.regions.lock();
        let runs_data = regions.runs_data;
        let (_, region) = regions
            .containing_mut(base)
            .ok_or(NtStatus::CONFLICTING_ADDRESSES)?;
        if range.is_empty() || range.end > region.end {
            return Err(NtStatus::CONFLICTING_ADDRESSES);
        }
        region.follow_section(&range, runs_data)?;
        let mut previous = None;
        for (_, page) in region.pages.within(range.clone()) {
            let Page::Committed(value) = page else {
                return Err(NtStatus::NOT_COMMITTED);
            };
            previous.get_or_insert(value);
        }
        protect(&range, value.host_where(runs_data))?;
        region.pages.set(range.clone(), Page::Committed(value));
        Self::tell_drivers(regions, &range, false);
        Ok((range, previous.ok_or(NtStatus::NOT_COMMITTED)?))
    }

    pub(crate) fn query(&self, address: usize) -> Query {
        let regions = self.regions.lock();
        let page = page_floor(address);
        if let Some((base, region)) = regions.containing(page)
            && let Some((run, value)) = region.seen_from(page)
        {
            return Query::Used {
                allocation_base: base,
                allocation_protect: region.protect,
                kind: region.kind,
                run,
                page: value,
            };
        }
        let end = regions
            .by_base
            .range(page..)
            .next()
            .map_or(HIGHEST_USER_ADDRESS + 1, |(&base, _)| base);
        Query::Free(page..end)
    }

    pub(crate) fn mapped_file(&self, address: usize) -> Option<PathBuf> {
        let regions = self.regions.lock();
        let (_, region) = regions.containing(address)?;
        region.file.as_deref().map(Path::to_owned)
    }

    pub(crate) fn committed(&self) -> usize {
        self.regions.lock().committed
    }

    pub(crate) fn images(&self) -> Vec<MappedImage> {
        let regions = self.regions.lock();
        let images = regions
            .by_base
            .iter()
            .filter(|(_, region)| region.kind == Kind::Image);
        images
            .filter_map(|(base, region)| {
                let path = region.file.as_deref()?.to_owned();
                Some(MappedImage { base: *base, path })
            })
            .collect()
    }

    pub(crate) fn region_sizes(&self, base: usize) -> (usize, usize) {
        let regions = self.regions.lock();
        let Some(region) = regions.by_base.get(&base) else {
            return (0, 0);
        };
        let committed = region
            .seen_within(base..region.end)
            .into_iter()
            .filter(|(_, page)| *page != Page::Reserved)
            .map(|(run, _)| run.len())
            .sum();
        (region.end - base, committed)
    }

    pub(crate) fn discard(&self, base: usize, len: usize) -> Result<(), NtStatus> {
        unsafe { rustix::mm::madvise(base as *mut _, len, Advice::LinuxFree) }.map_err(translate)
    }

    pub(crate) fn map(
        &self,
        len: usize,
        placement: Placement,
        kind: Kind,
        source: Source<'_>,
        value: Protect,
        views: &[View],
    ) -> Result<Range<usize>, NtStatus> {
        let mut regions = self.regions.lock();
        let runs_data = regions.runs_data;
        let len = page_ceiling(len).ok_or(NtStatus::INVALID_PARAMETER)?;
        let range = regions.claim(len, placement)?;
        regions.insert(range.clone(), kind, value);
        if let Some(region) = regions.by_base.get_mut(&range.start) {
            region.file = source.path.map(Box::from);
            region.promise = source
                .commitment
                .map(|commitment| Promise::new(commitment, range.start, source.offset));
        }
        for view in views {
            let target = range.start + view.range.start..range.start + view.range.end;
            let sharing = if kind == Kind::Image || view.protect.is_copy_on_write() {
                MapFlags::PRIVATE
            } else {
                MapFlags::SHARED
            };
            let rights = match source.commitment {
                Some(_) => ProtFlags::empty(),
                None => view.protect.host_where(runs_data),
            };
            let mapped = unsafe {
                rustix::mm::mmap(
                    target.start as *mut _,
                    target.len(),
                    rights,
                    sharing | MapFlags::FIXED,
                    source.file,
                    source.offset + view.range.start as u64,
                )
            };
            if let Err(error) = mapped {
                regions.by_base.remove(&range.start);
                unsafe { rustix::mm::munmap(range.start as *mut _, range.len()) }
                    .map_err(translate)?;
                return Err(translate(error));
            }
            if let Some(region) = regions.by_base.get_mut(&range.start) {
                match source.commitment {
                    Some(_) => region.follow_section(&target, runs_data)?,
                    None => region.pages.set(target, Page::Committed(view.protect)),
                }
            }
        }
        Ok(range)
    }

    pub(crate) fn unmap(&self, address: usize, keeps_room: bool) -> Result<Range<usize>, NtStatus> {
        let mut regions = self.regions.lock();
        let (base, region) = regions
            .containing(address)
            .filter(|(_, region)| region.kind != Kind::Private)
            .ok_or(NtStatus::NOT_MAPPED_VIEW)?;
        let range = base..region.end;
        if keeps_room {
            erase(&range)?;
            regions.keep(range.clone());
            Self::tell_drivers(regions, &range, true);
            return Ok(range);
        }
        unsafe { rustix::mm::munmap(range.start as *mut _, range.len()) }.map_err(translate)?;
        regions.by_base.remove(&base);
        Self::tell_drivers(regions, &range, true);
        Ok(range)
    }

    pub(crate) fn allocate_stack(&self, reserve: usize, commit: usize) -> Result<Stack, NtStatus> {
        let reserve = reserve
            .max(commit + 2 * STACK_GUARD_LEN)
            .next_multiple_of(ALLOCATION_GRANULARITY);
        let commit = commit.max(PAGE_SIZE).next_multiple_of(PAGE_SIZE);
        let range = self.reserve(
            reserve,
            Placement::ANYWHERE,
            Protect::READ_WRITE,
            Reservation::Memory,
        )?;
        let limit = range.end - commit;
        let mut regions = self.regions.lock();
        regions.commit(limit..range.end, Protect::READ_WRITE)?;
        regions.commit(
            limit - STACK_GUARD_LEN..limit,
            Protect::READ_WRITE.with_guard(),
        )?;
        Ok(Stack {
            allocation: range.start,
            limit,
            base: range.end,
        })
    }

    pub(crate) fn fault(&self, address: usize, access: Access) -> Outcome {
        let page = page_floor(address);
        let mut regions = self.regions.lock();
        let runs_data = regions.runs_data;
        let Some((base, region)) = regions.containing_mut(page) else {
            return Outcome::Violation;
        };
        if region
            .follow_section(&(page..page + PAGE_SIZE), runs_data)
            .is_err()
        {
            return Outcome::Violation;
        }
        let Some((_, Page::Committed(value))) = region.pages.run_at(page) else {
            return Outcome::Violation;
        };
        if !value.is_guard() {
            return if value.allows(access) {
                Outcome::Resolved
            } else {
                Outcome::Violation
            };
        }
        let range = page..page + PAGE_SIZE;
        let disarmed = value.without_guard();
        if protect(&range, disarmed.host_where(runs_data)).is_err() {
            return Outcome::Violation;
        }
        region.pages.set(range, Page::Committed(disarmed));
        let Some(stack) = UserStack::holding(page) else {
            return Outcome::Guard;
        };
        stack.set_limit(page);
        if page < stack.allocation.max(base) + 2 * STACK_GUARD_LEN {
            return Outcome::StackOverflow;
        }
        let below = page - STACK_GUARD_LEN..page;
        let guard = disarmed.with_guard();
        if protect(&below, guard.host_where(runs_data)).is_err() {
            return Outcome::StackOverflow;
        }
        let change = region.set(below, Page::Committed(guard));
        regions.count(change);
        Outcome::Resolved
    }
}
