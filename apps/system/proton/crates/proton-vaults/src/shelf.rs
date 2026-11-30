use std::collections::BTreeSet;

use crate::folder_tree::FolderTree;
use crate::location::Location;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shelf {
    pub at: Location,
    pub depth: usize,
    pub nested: bool,
    pub open: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Expansion {
    open: BTreeSet<Location>,
}

impl Expansion {
    #[must_use]
    pub fn new(open: impl IntoIterator<Item = Location>) -> Expansion {
        Expansion {
            open: open.into_iter().collect(),
        }
    }

    #[must_use]
    pub fn is_open(&self, at: &Location) -> bool {
        self.open.contains(at)
    }

    pub fn toggle(&mut self, at: &Location) {
        if !self.open.remove(at) {
            self.open.insert(at.clone());
        }
    }

    pub fn reveal(&mut self, tree: Option<&FolderTree>, at: &Location) -> bool {
        let mut opened = self.open.insert(Location::vault(at.share.clone()));
        let (Some(tree), Some(folder)) = (tree, at.folder.as_ref()) else {
            return opened;
        };
        for folder in tree.path(folder) {
            opened |= self.open.insert(folder.location());
        }
        opened
    }

    pub fn retain(&mut self, keep: impl FnMut(&Location) -> bool) -> bool {
        let before = self.open.len();
        self.open.retain(keep);
        self.open.len() != before
    }

    pub fn locations(&self) -> impl Iterator<Item = &Location> {
        self.open.iter()
    }
}
