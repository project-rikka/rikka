use crate::id::SpaceId;
use crate::model::space::Folder;
use crate::store::Store;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RailEntry {
    Space(SpaceId),
    Folder(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RailSpot {
    Before(RailEntry),
    End,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SpaceSpot {
    Rail(RailSpot),
    Folder { folder: String, before: SpaceId },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RailMove {
    Space { space: SpaceId, to: SpaceSpot },
    Folder { folder: String, to: RailSpot },
    Stack { space: SpaceId, onto: SpaceId },
    File { space: SpaceId, folder: String },
}

impl Store {
    #[must_use]
    pub fn arranged(&self, change: &RailMove) -> Option<Vec<Folder>> {
        let held = Shelf::of(self).entries;
        let mut shelf = Shelf {
            entries: held.clone(),
        };
        shelf.apply(change)?;
        (shelf.entries != held).then_some(shelf.entries)
    }
}

struct Taken {
    entry: usize,
    emptied: bool,
}

struct Shelf {
    entries: Vec<Folder>,
}

impl Shelf {
    fn of(store: &Store) -> Shelf {
        let mut entries: Vec<Folder> = store
            .unplaced()
            .into_iter()
            .map(|space| loose(space.id))
            .collect();
        for folder in &store.folders {
            match &folder.id {
                Some(_) => entries.push(folder.clone()),
                None => entries.extend(folder.spaces.iter().map(|space| loose(*space))),
            }
        }
        Shelf { entries }
    }

    fn apply(&mut self, change: &RailMove) -> Option<()> {
        match change {
            RailMove::Space {
                space,
                to: SpaceSpot::Rail(spot),
            } => {
                let taken = self.take(*space)?;
                let at = self.spot(spot)?;
                let at = self.settle(taken, at);
                self.entries.insert(at, loose(*space));
            }
            RailMove::Space {
                space,
                to: SpaceSpot::Folder { folder, before },
            } => {
                let taken = self.take(*space)?;
                self.settle(taken, 0);
                let entry = self.folder(folder)?;
                let spaces = &mut self.entries[entry].spaces;
                let at = spaces.iter().position(|held| held == before)?;
                spaces.insert(at, *space);
            }
            RailMove::Folder { folder, to } => {
                let entry = self.folder(folder)?;
                let moved = self.entries.remove(entry);
                let at = self.spot(to)?;
                self.entries.insert(at, moved);
            }
            RailMove::Stack { space, onto } => {
                if space == onto {
                    return None;
                }
                let id = self.fresh_id();
                let taken = self.take(*space)?;
                self.settle(taken, 0);
                let entry = self.entry(&RailEntry::Space(*onto))?;
                self.entries[entry] = Folder {
                    id: Some(id),
                    name: None,
                    color: None,
                    spaces: vec![*onto, *space],
                };
            }
            RailMove::File { space, folder } => {
                let taken = self.take(*space)?;
                if !(taken.emptied && self.entries[taken.entry].id.as_deref() == Some(folder)) {
                    self.settle(taken, 0);
                }
                let entry = self.folder(folder)?;
                self.entries[entry].spaces.push(*space);
            }
        }
        Some(())
    }

    fn take(&mut self, space: SpaceId) -> Option<Taken> {
        let entry = self
            .entries
            .iter()
            .position(|folder| folder.spaces.contains(&space))?;
        let spaces = &mut self.entries[entry].spaces;
        spaces.retain(|held| *held != space);
        Some(Taken {
            entry,
            emptied: spaces.is_empty(),
        })
    }

    fn settle(&mut self, taken: Taken, at: usize) -> usize {
        if !taken.emptied {
            return at;
        }
        self.entries.remove(taken.entry);
        match at > taken.entry {
            true => at - 1,
            false => at,
        }
    }

    fn spot(&self, spot: &RailSpot) -> Option<usize> {
        match spot {
            RailSpot::Before(entry) => self.entry(entry),
            RailSpot::End => Some(self.entries.len()),
        }
    }

    fn entry(&self, entry: &RailEntry) -> Option<usize> {
        match entry {
            RailEntry::Space(space) => self
                .entries
                .iter()
                .position(|folder| folder.id.is_none() && folder.spaces == [*space]),
            RailEntry::Folder(id) => self.folder(id),
        }
    }

    fn folder(&self, id: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|folder| folder.id.as_deref() == Some(id))
    }

    fn fresh_id(&self) -> String {
        let taken: Vec<i64> = self
            .entries
            .iter()
            .filter_map(|folder| folder.id.as_deref()?.parse().ok())
            .collect();
        let next = taken
            .iter()
            .max()
            .map_or(Some(1), |most| most.checked_add(1));
        let fresh = next
            .filter(|id| *id > 0)
            .unwrap_or_else(|| (1..).find(|id| !taken.contains(id)).unwrap_or(1));
        fresh.to_string()
    }
}

fn loose(space: SpaceId) -> Folder {
    Folder {
        id: None,
        name: None,
        color: None,
        spaces: vec![space],
    }
}
