use rikka_physics_core::{BitSet, IdPool};

use crate::body::NONE;

#[derive(Clone, Copy, Debug)]
pub(crate) struct IslandList {
    pub head: u32,
    pub tail: u32,
    pub count: u32,
}

impl IslandList {
    pub(crate) const EMPTY: Self = Self {
        head: NONE,
        tail: NONE,
        count: 0,
    };
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Island {
    pub set: u32,
    pub local: u32,
    pub bodies: IslandList,
    pub contacts: IslandList,
    pub joints: IslandList,
    pub constraint_removed: u32,
    pub dirty: bool,
    pub alive: bool,
    pub since_poke: f32,
    poke_slot: u32,
}

#[derive(Debug, Default)]
pub(crate) struct Islands {
    pub records: Vec<Island>,
    ids: IdPool,
    poked: Vec<u32>,
}

impl Islands {
    pub(crate) fn allocate(&mut self, set: u32, local: u32) -> u32 {
        let id = self.ids.alloc();
        let island = Island {
            set,
            local,
            bodies: IslandList::EMPTY,
            contacts: IslandList::EMPTY,
            joints: IslandList::EMPTY,
            constraint_removed: 0,
            dirty: true,
            alive: true,
            since_poke: f32::INFINITY,
            poke_slot: NONE,
        };
        if id as usize == self.records.len() {
            self.records.push(island);
        } else {
            self.records[id as usize] = island;
        }
        id
    }

    pub(crate) fn free(&mut self, id: u32) {
        self.unpoke(id);
        self.records[id as usize].alive = false;
        self.ids.free(id);
    }

    pub(crate) fn poke(&mut self, id: u32) {
        let record = &mut self.records[id as usize];
        record.since_poke = 0.0;
        if record.poke_slot == NONE {
            record.poke_slot = self.poked.len() as u32;
            self.poked.push(id);
        }
    }

    pub(crate) fn unpoke(&mut self, id: u32) {
        let record = &mut self.records[id as usize];
        let slot = record.poke_slot;
        if slot == NONE {
            return;
        }
        record.poke_slot = NONE;
        record.since_poke = f32::INFINITY;
        self.poked.swap_remove(slot as usize);
        if let Some(&moved) = self.poked.get(slot as usize) {
            self.records[moved as usize].poke_slot = slot;
        }
    }

    pub(crate) fn age_pokes(&mut self, dt: f32, time_to_sleep: f32, awake: &mut BitSet) {
        let mut slot = 0;
        while let Some(&id) = self.poked.get(slot) {
            let record = &mut self.records[id as usize];
            record.since_poke += dt;
            if record.since_poke < time_to_sleep {
                awake.set_growing(id as usize);
                slot += 1;
            } else {
                self.unpoke(id);
            }
        }
    }

    #[inline]
    pub(crate) fn get(&self, id: u32) -> &Island {
        &self.records[id as usize]
    }

    #[inline]
    pub(crate) fn get_mut(&mut self, id: u32) -> &mut Island {
        &mut self.records[id as usize]
    }
}
