use std::collections::{HashMap, HashSet};

use rikka_proton_pass::FolderId;

use crate::folder::Folder;
use crate::limits::{FolderLimit, FolderLimits, MoveBlock};

#[derive(Clone, Debug)]
pub struct Mover<'tree> {
    tree: &'tree FolderTree,
    origin: Option<FolderId>,
    subtree: HashSet<FolderId>,
    height: usize,
    limits: FolderLimits,
}

impl Mover<'_> {
    #[must_use]
    pub fn block(&self, parent: Option<&FolderId>) -> Option<MoveBlock> {
        if self.origin.as_ref() == parent {
            return Some(MoveBlock::Here);
        }
        if parent.is_some_and(|parent| self.subtree.contains(parent)) {
            return Some(MoveBlock::Inside);
        }
        if self.tree.children(parent).count() >= self.limits.children {
            return Some(MoveBlock::Children);
        }
        if self.tree.depth(parent) + 1 + self.height > self.limits.depth {
            return Some(MoveBlock::Depth);
        }
        None
    }
}

#[derive(Clone, Debug, Default)]
pub struct FolderTree {
    folders: HashMap<FolderId, Folder>,
    children: HashMap<Option<FolderId>, Vec<FolderId>>,
}

impl FolderTree {
    #[must_use]
    pub fn new(folders: Vec<Folder>) -> FolderTree {
        let mut tree = FolderTree {
            folders: folders
                .into_iter()
                .map(|folder| (folder.id.clone(), folder))
                .collect(),
            children: HashMap::new(),
        };
        tree.link();
        tree
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.folders.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.folders.len()
    }

    #[must_use]
    pub fn get(&self, id: &FolderId) -> Option<&Folder> {
        self.folders.get(id)
    }

    #[must_use]
    pub fn contains(&self, id: &FolderId) -> bool {
        self.folders.contains_key(id)
    }

    pub fn children(&self, parent: Option<&FolderId>) -> impl Iterator<Item = &Folder> {
        self.children
            .get(&parent.cloned())
            .into_iter()
            .flatten()
            .filter_map(|id| self.folders.get(id))
    }

    #[must_use]
    pub fn has_children(&self, parent: Option<&FolderId>) -> bool {
        self.children(parent).next().is_some()
    }

    #[must_use]
    pub fn walk(&self) -> Vec<(usize, &Folder)> {
        let mut walked = Vec::with_capacity(self.len());
        let mut pending: Vec<(usize, &Folder)> =
            self.children(None).map(|folder| (1, folder)).collect();
        pending.reverse();
        while let Some((depth, folder)) = pending.pop() {
            walked.push((depth, folder));
            let children: Vec<&Folder> = self.children(Some(&folder.id)).collect();
            pending.extend(children.into_iter().rev().map(|child| (depth + 1, child)));
        }
        walked
    }

    #[must_use]
    pub fn path(&self, id: &FolderId) -> Vec<&Folder> {
        let mut path = Vec::new();
        let mut seen = HashSet::new();
        let mut current = self.folders.get(id);
        while let Some(folder) = current {
            if !seen.insert(&folder.id) {
                break;
            }
            path.push(folder);
            current = folder
                .parent
                .as_ref()
                .and_then(|parent| self.folders.get(parent));
        }
        path.reverse();
        path
    }

    #[must_use]
    pub fn subtree(&self, id: &FolderId) -> HashSet<FolderId> {
        let mut reached = HashSet::new();
        if !self.folders.contains_key(id) {
            return reached;
        }
        let mut pending = vec![id.clone()];
        while let Some(current) = pending.pop() {
            if !reached.insert(current.clone()) {
                continue;
            }
            pending.extend(self.children(Some(&current)).map(|child| child.id.clone()));
        }
        reached
    }

    #[must_use]
    pub fn creation_block(
        &self,
        parent: Option<&FolderId>,
        limits: FolderLimits,
    ) -> Option<FolderLimit> {
        if self.len() >= limits.count {
            return Some(FolderLimit::Count);
        }
        if self.children(parent).count() >= limits.children {
            return Some(FolderLimit::Children);
        }
        if self.depth(parent) >= limits.depth {
            return Some(FolderLimit::Depth);
        }
        None
    }

    #[must_use]
    pub fn move_block(
        &self,
        id: &FolderId,
        parent: Option<&FolderId>,
        limits: FolderLimits,
    ) -> Option<MoveBlock> {
        self.mover(id, limits)?.block(parent)
    }

    #[must_use]
    pub fn mover(&self, id: &FolderId, limits: FolderLimits) -> Option<Mover<'_>> {
        let folder = self.folders.get(id)?;
        Some(Mover {
            tree: self,
            origin: folder.parent.clone(),
            subtree: self.subtree(id),
            height: self.height(id),
            limits,
        })
    }

    pub fn remove(&mut self, id: &FolderId) -> HashSet<FolderId> {
        let removed = self.subtree(id);
        self.folders.retain(|id, _| !removed.contains(id));
        self.link();
        removed
    }

    pub fn insert(&mut self, folder: Folder) {
        self.folders.insert(folder.id.clone(), folder);
        self.link();
    }

    pub fn rename(&mut self, id: &FolderId, name: &str) {
        if let Some(folder) = self.folders.get_mut(id) {
            name.clone_into(&mut folder.name);
            self.link();
        }
    }

    fn depth(&self, parent: Option<&FolderId>) -> usize {
        parent.map_or(0, |parent| self.path(parent).len())
    }

    fn height(&self, id: &FolderId) -> usize {
        let mut height = 0;
        let mut level: Vec<FolderId> = vec![id.clone()];
        let mut seen = HashSet::new();
        loop {
            let next: Vec<FolderId> = level
                .iter()
                .filter(|id| seen.insert((*id).clone()))
                .flat_map(|id| self.children(Some(id)).map(|child| child.id.clone()))
                .collect();
            if next.is_empty() {
                return height;
            }
            height += 1;
            level = next;
        }
    }

    fn link(&mut self) {
        let mut grouped: HashMap<Option<FolderId>, Vec<(String, &Folder)>> = HashMap::new();
        for folder in self.folders.values() {
            let parent = folder
                .parent
                .clone()
                .filter(|parent| self.folders.contains_key(parent));
            grouped
                .entry(parent)
                .or_default()
                .push((folder.name.to_lowercase(), folder));
        }
        self.children = grouped
            .into_iter()
            .map(|(parent, mut siblings)| {
                siblings.sort_by(|(one_key, one), (other_key, other)| {
                    rikka_format::natural_cmp(one_key, other_key)
                        .then_with(|| one.name.cmp(&other.name))
                        .then_with(|| one.id.cmp(&other.id))
                });
                let ids = siblings
                    .into_iter()
                    .map(|(_, folder)| folder.id.clone())
                    .collect();
                (parent, ids)
            })
            .collect();
    }
}
