use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use rikka_proton_pass::{
    FolderId, ItemId, Share, ShareId, ShareRole, ShareTarget, VaultColor, VaultIcon,
};

use crate::decrypted_item::DecryptedItem;
use crate::entry::Entry;
use crate::folder::Folder;
use crate::folder_tree::FolderTree;
use crate::location::Location;
use crate::opened::OpenedItem;
use crate::options::SortKey;
use crate::shelf::{Expansion, Shelf};

#[derive(Clone, Debug)]
pub struct Vault {
    pub share: ShareId,
    pub name: String,
    pub description: String,
    pub icon: i32,
    pub color: i32,
    pub writable: bool,
}

impl Vault {
    #[must_use]
    pub fn from_share(share: &Share) -> Option<Vault> {
        if share.target() != ShareTarget::Vault {
            return None;
        }
        let vault = share.vault();

        Some(Vault {
            share: share.id().clone(),
            name: vault.map_or("", |vault| vault.name.as_str()).to_owned(),
            description: vault
                .and_then(|vault| vault.description())
                .unwrap_or_default()
                .to_owned(),
            icon: vault.map_or(VaultIcon::Unspecified as i32, |vault| vault.icon() as i32),
            color: vault.map_or(VaultColor::Unspecified as i32, |vault| vault.color() as i32),
            writable: share.role() != ShareRole::Viewer,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemScope {
    #[default]
    All,
    Trash,
}

#[derive(Default)]
pub struct Vaults {
    vaults: Vec<Vault>,
    listed: HashMap<ShareId, Listing>,
    folders: HashMap<ShareId, FolderTree>,
    places: Vec<(Location, String)>,
    ordered: Vec<Indexed>,
    shown: Arc<Vec<Arc<Entry>>>,
    counts: HashMap<ShareId, usize>,
    all: usize,
    trashed: usize,
    chosen: Option<Location>,
    scope: ItemScope,
    sorted: SortKey,
    keyword: String,
}

#[derive(Default)]
struct Listing {
    entries: HashMap<ItemId, Indexed>,
    details: HashMap<ItemId, OpenedItem>,
}

impl Listing {
    fn from_items(items: Vec<DecryptedItem>) -> Listing {
        let mut listing = Listing::default();
        for unlocked in items {
            listing.put(unlocked);
        }
        listing
    }

    fn put(&mut self, unlocked: DecryptedItem) {
        let DecryptedItem { entry, opened } = unlocked;
        self.details.insert(entry.id.clone(), opened);
        self.entries
            .insert(entry.id.clone(), Indexed::from_entry(entry));
    }

    fn remove(&mut self, id: &ItemId) {
        self.entries.remove(id);
        self.details.remove(id);
    }
}

#[derive(Clone)]
struct Indexed {
    entry: Arc<Entry>,
    folded: Arc<str>,
}

impl Indexed {
    fn from_entry(entry: Entry) -> Indexed {
        Indexed {
            folded: entry.folded().into(),
            entry: Arc::new(entry),
        }
    }
}

enum Scope<'a> {
    Everywhere,
    Level(&'a Location),
    Vault(&'a ShareId),
    Below(&'a ShareId, HashSet<FolderId>),
}

impl Scope<'_> {
    fn holds(&self, entry: &Entry) -> bool {
        match self {
            Scope::Everywhere => true,
            Scope::Level(at) => entry.share == at.share && entry.folder == at.folder,
            Scope::Vault(share) => &entry.share == *share,
            Scope::Below(share, folders) => {
                &entry.share == *share
                    && entry
                        .folder
                        .as_ref()
                        .is_some_and(|folder| folders.contains(folder))
            }
        }
    }
}

impl Vaults {
    #[must_use]
    pub fn new() -> Vaults {
        Vaults::default()
    }

    #[must_use]
    pub fn vaults(&self) -> &[Vault] {
        &self.vaults
    }

    #[must_use]
    pub fn vault(&self, share: &ShareId) -> Option<&Vault> {
        self.vaults.iter().find(|vault| &vault.share == share)
    }

    #[must_use]
    pub fn selected(&self) -> Option<&Location> {
        self.chosen.as_ref()
    }

    #[must_use]
    pub fn scope(&self) -> ItemScope {
        self.scope
    }

    #[must_use]
    pub fn sorted(&self) -> SortKey {
        self.sorted
    }

    #[must_use]
    pub fn filter(&self) -> &str {
        &self.keyword
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        !self.vaults.is_empty()
    }

    #[must_use]
    pub fn folders(&self, share: &ShareId) -> Option<&FolderTree> {
        self.folders.get(share)
    }

    #[must_use]
    pub fn folder(&self, at: &Location) -> Option<&Folder> {
        self.folders.get(&at.share)?.get(at.folder.as_ref()?)
    }

    #[must_use]
    pub fn path(&self, at: &Location) -> Vec<&Folder> {
        match (self.folders.get(&at.share), at.folder.as_ref()) {
            (Some(tree), Some(folder)) => tree.path(folder),
            _ => Vec::new(),
        }
    }

    #[must_use]
    pub fn place(&self, at: &Location) -> String {
        let vault = self
            .vault(&at.share)
            .map(|vault| vault.name.clone())
            .unwrap_or_default();
        std::iter::once(vault)
            .chain(self.path(at).into_iter().map(|folder| folder.name.clone()))
            .collect::<Vec<_>>()
            .join(" › ")
    }

    #[must_use]
    pub fn places(&self) -> &[(Location, String)] {
        &self.places
    }

    fn rebuild_places(&mut self) {
        let mut places = Vec::new();
        for vault in self.vaults.iter().filter(|vault| vault.writable) {
            places.push((Location::vault(vault.share.clone()), vault.name.clone()));
            if let Some(tree) = self.folders.get(&vault.share) {
                for (_, folder) in tree.walk() {
                    let at = folder.location();
                    places.push((at.clone(), self.place(&at)));
                }
            }
        }
        self.places = places;
    }

    #[must_use]
    pub fn exists(&self, at: &Location) -> bool {
        self.vault(&at.share).is_some()
            && at.folder.as_ref().is_none_or(|folder| {
                self.folders
                    .get(&at.share)
                    .is_some_and(|tree| tree.contains(folder))
            })
    }

    #[must_use]
    pub fn shelves(&self, expansion: &Expansion) -> Vec<Shelf> {
        let mut shelves = Vec::new();
        for vault in &self.vaults {
            let at = Location::vault(vault.share.clone());
            let tree = self.folders.get(&vault.share);
            let nested = tree.is_some_and(|tree| tree.has_children(None));
            let open = nested && expansion.is_open(&at);
            shelves.push(Shelf {
                at,
                depth: 0,
                nested,
                open,
            });
            if let (true, Some(tree)) = (open, tree) {
                shelve_folders(tree, None, 1, expansion, &mut shelves);
            }
        }
        shelves
    }

    pub fn restore(
        &mut self,
        vaults: Vec<Vault>,
        lists: Vec<(ShareId, Vec<DecryptedItem>)>,
        folders: Vec<(ShareId, Vec<Folder>)>,
    ) {
        for (share, items) in lists {
            self.listed.insert(share, Listing::from_items(items));
        }
        for (share, listed) in folders {
            self.folders.insert(share, FolderTree::new(listed));
        }
        self.set_vaults(vaults);
    }

    pub fn set_vaults(&mut self, vaults: Vec<Vault>) {
        let known = |share: &ShareId| vaults.iter().any(|vault| &vault.share == share);
        self.listed.retain(|share, _| known(share));
        self.folders.retain(|share, _| known(share));
        self.vaults = vaults;
        self.rebuild_places();
        self.keep_chosen();
        self.gathered();
    }

    pub fn synced(&mut self, share: &ShareId, items: Vec<DecryptedItem>) {
        self.listed
            .insert(share.clone(), Listing::from_items(items));
        self.gathered();
    }

    pub fn set_folders(&mut self, share: &ShareId, folders: Vec<Folder>) {
        self.folders.insert(share.clone(), FolderTree::new(folders));
        self.rebuild_places();
        self.keep_chosen();
        self.settle();
    }

    pub fn remove_folder(&mut self, at: &Location) {
        let Some(folder) = at.folder.as_ref() else {
            return;
        };
        let Some(tree) = self.folders.get_mut(&at.share) else {
            return;
        };
        let removed = tree.remove(folder);
        if let Some(listing) = self.listed.get_mut(&at.share) {
            let gone: Vec<ItemId> = listing
                .entries
                .values()
                .filter(|indexed| {
                    indexed
                        .entry
                        .folder
                        .as_ref()
                        .is_some_and(|folder| removed.contains(folder))
                })
                .map(|indexed| indexed.entry.id.clone())
                .collect();
            for id in &gone {
                listing.remove(id);
            }
        }
        self.rebuild_places();
        self.keep_chosen();
        self.gathered();
    }

    pub fn add_folder(&mut self, folder: Folder) {
        self.folders
            .entry(folder.share.clone())
            .or_default()
            .insert(folder);
        self.rebuild_places();
    }

    pub fn rename_folder(&mut self, at: &Location, name: &str) {
        if let (Some(tree), Some(folder)) = (self.folders.get_mut(&at.share), at.folder.as_ref()) {
            tree.rename(folder, name);
            self.rebuild_places();
        }
    }

    pub fn relocate(&mut self, share: &ShareId, ids: &[ItemId], folder: Option<&FolderId>) {
        for id in ids {
            self.amend(share, id, |entry| entry.folder = folder.cloned());
        }
        self.gathered();
    }

    pub fn select(&mut self, at: Option<Location>) {
        self.chosen = at;
        self.scope = ItemScope::All;
        self.settle();
    }

    pub fn show(&mut self, scope: ItemScope) {
        self.scope = scope;
        self.settle();
    }

    pub fn sort(&mut self, sorted: SortKey) {
        self.sorted = sorted;
        self.order();
        self.settle();
    }

    pub fn set_filter(&mut self, keyword: impl AsRef<str>) {
        self.keyword = keyword.as_ref().trim().to_lowercase();
        self.settle();
    }

    #[must_use]
    pub fn count(&self, share: &ShareId) -> usize {
        self.counts.get(share).copied().unwrap_or_default()
    }

    #[must_use]
    pub fn trashed(&self) -> usize {
        self.trashed
    }

    #[must_use]
    pub fn all(&self) -> usize {
        self.all
    }

    #[must_use]
    pub fn shown(&self) -> &Arc<Vec<Arc<Entry>>> {
        &self.shown
    }

    #[must_use]
    pub fn entry(&self, share: &ShareId, id: &ItemId) -> Option<&Entry> {
        self.listed
            .get(share)?
            .entries
            .get(id)
            .map(|indexed| indexed.entry.as_ref())
    }

    #[must_use]
    pub fn listed(&self, share: &ShareId) -> Vec<Arc<Entry>> {
        self.listed.get(share).map_or_else(Vec::new, |listing| {
            listing
                .entries
                .values()
                .map(|indexed| Arc::clone(&indexed.entry))
                .collect()
        })
    }

    #[must_use]
    pub fn filed_in(&self, at: &Location) -> Vec<Arc<Entry>> {
        self.listed.get(&at.share).map_or_else(Vec::new, |listing| {
            listing
                .entries
                .values()
                .filter(|indexed| !indexed.entry.trashed && indexed.entry.folder == at.folder)
                .map(|indexed| Arc::clone(&indexed.entry))
                .collect()
        })
    }

    #[must_use]
    pub fn has_filed(&self, at: &Location) -> bool {
        self.listed.get(&at.share).is_some_and(|listing| {
            listing
                .entries
                .values()
                .any(|indexed| !indexed.entry.trashed && indexed.entry.folder == at.folder)
        })
    }

    #[must_use]
    pub fn opened(&self, share: &ShareId, id: &ItemId) -> Option<OpenedItem> {
        let listing = self.listed.get(share)?;
        let entry = &listing.entries.get(id)?.entry;
        let mut opened = listing.details.get(id)?.clone();
        opened.pinned = entry.pinned;
        opened.trashed = entry.trashed;
        Some(opened)
    }

    pub fn put(&mut self, unlocked: DecryptedItem) {
        self.listed
            .entry(unlocked.entry.share.clone())
            .or_default()
            .put(unlocked);
        self.gathered();
    }

    pub fn remove(&mut self, share: &ShareId, ids: &[ItemId]) {
        if let Some(listing) = self.listed.get_mut(share) {
            for id in ids {
                listing.remove(id);
            }
        }
        self.gathered();
    }

    pub fn set_trashed(&mut self, share: &ShareId, ids: &[ItemId], trashed: bool) {
        for id in ids {
            self.amend(share, id, |entry| entry.trashed = trashed);
        }
        self.gathered();
    }

    pub fn set_pinned(&mut self, share: &ShareId, id: &ItemId, pinned: bool) {
        self.amend(share, id, |entry| entry.pinned = pinned);
        self.gathered();
    }

    fn amend(&mut self, share: &ShareId, id: &ItemId, change: impl FnOnce(&mut Entry)) {
        if let Some(indexed) = self
            .listed
            .get_mut(share)
            .and_then(|listing| listing.entries.get_mut(id))
        {
            change(Arc::make_mut(&mut indexed.entry));
        }
    }

    fn keep_chosen(&mut self) {
        let Some(chosen) = &self.chosen else {
            return;
        };
        if self.vault(&chosen.share).is_none() {
            self.chosen = None;
        } else if !self.exists(chosen) {
            self.chosen = Some(Location::vault(chosen.share.clone()));
        }
    }

    fn gathered(&mut self) {
        self.counts = self
            .listed
            .iter()
            .map(|(share, listing)| {
                (
                    share.clone(),
                    listing
                        .entries
                        .values()
                        .filter(|indexed| !indexed.entry.trashed)
                        .count(),
                )
            })
            .collect();
        self.all = self.counts.values().sum();
        self.trashed = self
            .listed
            .values()
            .flat_map(|listing| listing.entries.values())
            .filter(|indexed| indexed.entry.trashed)
            .count();
        self.order();
        self.settle();
    }

    fn order(&mut self) {
        let sorted = self.sorted;
        let mut ordered: Vec<Indexed> = self
            .listed
            .values()
            .flat_map(|listing| listing.entries.values().cloned())
            .collect();
        ordered.sort_by(|one, other| {
            let (one, other) = (&one.entry, &other.entry);
            other
                .pinned
                .cmp(&one.pinned)
                .then_with(|| sorted.compare(one, other))
                .then_with(|| one.id.cmp(&other.id))
        });
        self.ordered = ordered;
    }

    fn scoped(&self) -> Scope<'_> {
        let Some(at) = self
            .chosen
            .as_ref()
            .filter(|_| self.scope == ItemScope::All)
        else {
            return Scope::Everywhere;
        };
        if self.keyword.is_empty() {
            return Scope::Level(at);
        }
        match (&at.folder, self.folders.get(&at.share)) {
            (None, _) => Scope::Vault(&at.share),
            (Some(folder), Some(tree)) => Scope::Below(&at.share, tree.subtree(folder)),
            (Some(folder), None) => Scope::Below(&at.share, HashSet::from([folder.clone()])),
        }
    }

    fn settle(&mut self) {
        let trash = self.scope == ItemScope::Trash;
        let keyword = self.keyword.as_str();
        let scope = self.scoped();

        let shown: Vec<Arc<Entry>> = self
            .ordered
            .iter()
            .filter(|indexed| {
                let entry = &indexed.entry;
                entry.trashed == trash
                    && scope.holds(entry)
                    && (keyword.is_empty() || indexed.folded.contains(keyword))
            })
            .map(|indexed| Arc::clone(&indexed.entry))
            .collect();
        self.shown = Arc::new(shown);
    }
}

fn shelve_folders(
    tree: &FolderTree,
    parent: Option<&FolderId>,
    depth: usize,
    expansion: &Expansion,
    shelves: &mut Vec<Shelf>,
) {
    for folder in tree.children(parent) {
        let at = folder.location();
        let nested = tree.has_children(Some(&folder.id));
        let open = nested && expansion.is_open(&at);
        shelves.push(Shelf {
            at,
            depth,
            nested,
            open,
        });
        if open {
            shelve_folders(tree, Some(&folder.id), depth + 1, expansion, shelves);
        }
    }
}

impl fmt::Debug for Vaults {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Vaults")
            .field("vaults", &self.vaults.len())
            .field("listed", &self.listed)
            .field("folders", &self.folders.len())
            .field("shown", &self.shown.len())
            .field("chosen", &self.chosen)
            .field("scope", &self.scope)
            .field("sorted", &self.sorted)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Listing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Listing")
            .field("entries", &self.entries.len())
            .field("details", &self.details.len())
            .finish()
    }
}
