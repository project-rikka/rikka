use std::hash::Hash;

#[derive(Clone, Debug)]
pub struct Slots<K> {
    held: Vec<Option<K>>,
}

impl<K: Clone + Eq + Hash> Slots<K> {
    #[must_use]
    pub fn new(capacity: u32) -> Self {
        Self {
            held: vec![None; capacity as usize],
        }
    }

    #[must_use]
    pub fn blank(&self) -> u32 {
        self.held.len() as u32
    }

    pub fn assign(&mut self, wanted: &[K]) -> Vec<Option<u32>> {
        for held in &mut self.held {
            if held.as_ref().is_some_and(|key| !wanted.contains(key)) {
                *held = None;
            }
        }
        wanted
            .iter()
            .map(|key| {
                if let Some(at) = self.held.iter().position(|held| held.as_ref() == Some(key)) {
                    return Some(at as u32);
                }
                let free = self.held.iter().position(Option::is_none)?;
                self.held[free] = Some(key.clone());
                Some(free as u32)
            })
            .collect()
    }

    #[must_use]
    pub fn key(&self, slot: u32) -> Option<&K> {
        self.held.get(slot as usize)?.as_ref()
    }

    pub fn taken(&self) -> impl Iterator<Item = (u32, &K)> {
        self.held
            .iter()
            .enumerate()
            .filter_map(|(slot, key)| Some((slot as u32, key.as_ref()?)))
    }
}
