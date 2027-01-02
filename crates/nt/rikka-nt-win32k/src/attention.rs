use rustc_hash::FxHashMap;

use crate::record::Record;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Attention {
    pub(crate) active: u32,
    pub(crate) focus: u32,
    pub(crate) capture: u32,
}

impl Attention {
    pub(crate) fn key_window(&self) -> u32 {
        match self.focus {
            0 => self.active,
            focus => focus,
        }
    }

    fn forget(&mut self, window: u32) {
        for slot in [&mut self.active, &mut self.focus, &mut self.capture] {
            if *slot == window {
                *slot = 0;
            }
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Attentions {
    all: FxHashMap<u32, Attention>,
    bonds: Vec<[u32; 2]>,
    records: FxHashMap<u32, Record>,
}

impl Attentions {
    pub(crate) fn lead(&self, thread: u32) -> u32 {
        if self.bonds.is_empty() {
            return thread;
        }
        let mut group = vec![thread];
        let mut index = 0;
        while let Some(&known) = group.get(index) {
            for [one, other] in &self.bonds {
                let next = match known {
                    known if known == *one => *other,
                    known if known == *other => *one,
                    _ => continue,
                };
                if !group.contains(&next) {
                    group.push(next);
                }
            }
            index += 1;
        }
        group.into_iter().min().unwrap_or(thread)
    }

    pub(crate) fn of(&self, thread: u32) -> Attention {
        self.all
            .get(&self.lead(thread))
            .copied()
            .unwrap_or_default()
    }

    pub(crate) fn change<R>(&mut self, thread: u32, change: impl FnOnce(&mut Attention) -> R) -> R {
        let answer = change(self.all.entry(self.lead(thread)).or_default());
        self.publish();
        answer
    }

    fn publish(&self) {
        for (thread, record) in &self.records {
            record.set_attention(self.of(*thread));
        }
    }

    pub(crate) fn add_thread(&mut self, thread: u32, record: Record) {
        self.records.insert(thread, record);
        record.set_attention(self.of(thread));
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Attention> {
        self.all.values()
    }

    pub(crate) fn attach(&mut self, one: u32, other: u32) {
        if one == other || self.bonds.contains(&[one, other]) {
            return;
        }
        let leads = [one, other].map(|thread| self.lead(thread));
        self.bonds.push([one, other]);
        if leads[0] == leads[1] {
            return;
        }
        let [first, second] = leads.map(|lead| self.all.remove(&lead).unwrap_or_default());
        let kept = if first.active == 0 { second } else { first };
        self.all.insert(self.lead(one), kept);
        self.publish();
    }

    pub(crate) fn detach(&mut self, one: u32, other: u32) -> bool {
        let shared = self.of(one);
        let before = self.bonds.len();
        self.bonds.retain(|bond| *bond != [one, other]);
        if self.bonds.len() == before {
            return false;
        }
        self.all.insert(self.lead(other), shared);
        self.publish();
        true
    }

    pub(crate) fn forget_thread(&mut self, thread: u32) {
        self.records.remove(&thread);
        let lead = self.lead(thread);
        let bonds = self.bonds.extract_if(.., |bond| bond.contains(&thread));
        let neighbors: Vec<u32> = bonds
            .flatten()
            .filter(|neighbor| *neighbor != thread)
            .collect();
        if lead == thread
            && let Some(shared) = self.all.remove(&thread)
        {
            for neighbor in neighbors {
                self.all.insert(self.lead(neighbor), shared);
            }
        }
    }

    pub(crate) fn forget_window(&mut self, window: u32) {
        for attention in self.all.values_mut() {
            attention.forget(window);
        }
        self.publish();
    }
}
