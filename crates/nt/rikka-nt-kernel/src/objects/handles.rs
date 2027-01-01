use std::sync::Arc;

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_shared::RwLock;

use super::Object;
use crate::files::File;
use crate::io::Request;

const HANDLE_STEP: u64 = 4;
const TAG_BITS: u64 = HANDLE_STEP - 1;

#[derive(Clone, Debug)]
struct Entry {
    object: Arc<Object>,
    access: u32,
    is_inherited: bool,
    is_protected: bool,
}

#[derive(Debug, Default)]
struct Slots {
    entries: Vec<Option<Entry>>,
    free: Vec<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct HandleTable {
    slots: RwLock<Slots>,
}

fn slot_of(handle: Handle) -> Option<usize> {
    let value = (handle.0 & !TAG_BITS).checked_sub(HANDLE_STEP)?;
    usize::try_from(value / HANDLE_STEP).ok()
}

impl HandleTable {
    pub(crate) fn insert(&self, object: Arc<Object>, access: u32, is_inherited: bool) -> Handle {
        object.add_handle();
        let access = object.mapping().granted(access);
        let entry = Some(Entry {
            object,
            access,
            is_inherited,
            is_protected: false,
        });
        let mut slots = self.slots.write();
        let slot = match slots.free.pop() {
            Some(slot) => {
                slots.entries[slot] = entry;
                slot
            }
            None => {
                slots.entries.push(entry);
                slots.entries.len() - 1
            }
        };
        Handle((slot as u64 + 1) * HANDLE_STEP)
    }

    fn entry(&self, handle: Handle) -> Result<Entry, NtStatus> {
        let slot = slot_of(handle).ok_or(NtStatus::INVALID_HANDLE)?;
        self.slots
            .read()
            .entries
            .get(slot)
            .cloned()
            .flatten()
            .ok_or(NtStatus::INVALID_HANDLE)
    }

    pub(crate) fn get(&self, handle: Handle) -> Result<Arc<Object>, NtStatus> {
        self.entry(handle).map(|entry| entry.object)
    }

    pub(crate) fn grant(&self, handle: Handle) -> Result<(u32, bool), NtStatus> {
        self.entry(handle)
            .map(|entry| (entry.access, entry.is_inherited))
    }

    pub(crate) fn is_protected(&self, handle: Handle) -> Result<bool, NtStatus> {
        self.entry(handle).map(|entry| entry.is_protected)
    }

    pub(crate) fn set_flags(
        &self,
        handle: Handle,
        is_inherited: bool,
        is_protected: bool,
    ) -> Result<(), NtStatus> {
        let slot = slot_of(handle).ok_or(NtStatus::INVALID_HANDLE)?;
        let mut slots = self.slots.write();
        let entry = slots.entries.get_mut(slot).and_then(Option::as_mut);
        let entry = entry.ok_or(NtStatus::INVALID_HANDLE)?;
        (entry.is_inherited, entry.is_protected) = (is_inherited, is_protected);
        Ok(())
    }

    pub(crate) fn inherited(&self, wanted: Option<&[Handle]>) -> Self {
        let slots = self.slots.read();
        let is_wanted = |slot: usize| {
            let handle = Handle((slot as u64 + 1) * HANDLE_STEP);
            wanted.is_none_or(|wanted| wanted.contains(&handle))
        };
        let entries: Vec<_> = slots
            .entries
            .iter()
            .enumerate()
            .map(|(slot, entry)| {
                entry
                    .clone()
                    .filter(|entry| entry.is_inherited && is_wanted(slot))
                    .inspect(|entry| entry.object.add_handle())
            })
            .collect();
        let free = (0..entries.len())
            .rev()
            .filter(|slot| entries[*slot].is_none())
            .collect();
        Self {
            slots: RwLock::new(Slots { entries, free }),
        }
    }

    pub(crate) fn adopt(&self, handle: Handle, from: &Self) -> Result<Handle, NtStatus> {
        if self.entry(handle).is_ok() {
            return Ok(handle);
        }
        let entry = from.entry(handle)?;
        entry.object.add_handle();
        let slot = slot_of(handle).ok_or(NtStatus::INVALID_HANDLE)?;
        let mut slots = self.slots.write();
        if slots.entries.len() <= slot {
            let first = slots.entries.len();
            slots.entries.resize_with(slot + 1, || None);
            slots.free.extend((first..=slot).rev());
        }
        slots.free.retain(|free| *free != slot);
        slots.entries[slot] = Some(entry);
        Ok(handle)
    }

    pub(crate) fn take_all(&self) -> Vec<Arc<Object>> {
        let slots = std::mem::take(&mut *self.slots.write());
        slots
            .entries
            .into_iter()
            .flatten()
            .map(|entry| entry.object)
            .collect()
    }

    pub(crate) fn abandon_mutants(&self, thread: u32) {
        let slots = self.slots.read();
        for entry in slots.entries.iter().flatten() {
            if let Object::Mutant(mutant) = &*entry.object {
                mutant.abandon(thread);
            }
        }
    }

    pub(crate) fn cancel_io(&self, is_wanted: impl Fn(&Request) -> bool) {
        for (_, object, ..) in self.list() {
            if let Ok(file) = object.expect::<File>() {
                file.completion.cancel(&is_wanted);
            }
        }
    }

    pub(crate) fn list(&self) -> Vec<(Handle, Arc<Object>, u32, bool)> {
        let slots = self.slots.read();
        let entries = slots.entries.iter().enumerate();
        entries
            .filter_map(|(slot, entry)| {
                let entry = entry.as_ref()?;
                let handle = Handle((slot as u64 + 1) * HANDLE_STEP);
                Some((
                    handle,
                    entry.object.clone(),
                    entry.access,
                    entry.is_inherited,
                ))
            })
            .collect()
    }

    pub(crate) fn len(&self) -> usize {
        let slots = self.slots.read();
        slots.entries.len() - slots.free.len()
    }

    pub(crate) fn close(&self, handle: Handle) -> Result<(), NtStatus> {
        let slot = slot_of(handle).ok_or(NtStatus::INVALID_HANDLE)?;
        let mut slots = self.slots.write();
        let entry = slots.entries.get_mut(slot);
        let closed = entry
            .ok_or(NtStatus::INVALID_HANDLE)?
            .take_if(|entry| !entry.is_protected);
        let Some(closed) = closed else {
            let is_open = slots.entries[slot].is_some();
            return Err(if is_open {
                NtStatus::HANDLE_NOT_CLOSABLE
            } else {
                NtStatus::INVALID_HANDLE
            });
        };
        slots.free.push(slot);
        drop(slots);
        closed.object.remove_handle();
        Ok(())
    }
}
