use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use animator_document::{Reference, Scene};
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse};
use rikka_fs::{Catalog, Relocation};

use crate::animator::Animator;
use crate::animator::filing::{FileSheet, Opening};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub(crate) reference: Reference,
    pub(crate) found: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Busy {
    Locating(usize),
    Searching,
}

#[derive(Debug)]
pub(crate) struct Relinking {
    pub(crate) scene: Box<Scene>,
    pub(crate) opening: Opening,
    pub(crate) entries: Vec<Entry>,
    pub(crate) busy: Option<Busy>,
    pub(crate) note: Option<Label>,
}

enum Chosen<T> {
    Done(T),
    Cancelled,
    Unasked(String),
}

type Found = Vec<(PathBuf, PathBuf)>;

impl Relinking {
    pub(crate) fn new(scene: Scene, opening: Opening, missing: Vec<Reference>) -> Self {
        Self {
            scene: Box::new(scene),
            opening,
            entries: missing
                .into_iter()
                .map(|reference| Entry {
                    reference,
                    found: None,
                })
                .collect(),
            busy: None,
            note: None,
        }
    }

    pub(crate) fn found(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.found.is_some())
            .count()
    }

    fn unresolved(&self) -> Vec<PathBuf> {
        self.entries
            .iter()
            .filter(|entry| entry.found.is_none())
            .map(|entry| entry.reference.path.clone())
            .collect()
    }

    fn settle(&mut self, found: Found) -> usize {
        let mut settled = 0;
        for (original, path) in found {
            if let Some(entry) = self
                .entries
                .iter_mut()
                .find(|entry| entry.reference.path == original)
            {
                entry.found = Some(path);
                settled += 1;
            }
        }
        settled
    }

    fn links(&self) -> BTreeMap<PathBuf, PathBuf> {
        self.entries
            .iter()
            .filter_map(|entry| Some((entry.reference.path.clone(), entry.found.clone()?)))
            .collect()
    }
}

fn located(original: &Path, chosen: PathBuf, others: &[PathBuf]) -> Found {
    let mut found = vec![(original.to_path_buf(), chosen.clone())];
    let Some(relocation) = Relocation::between(original, &chosen) else {
        return found;
    };
    for other in others.iter().filter(|other| other.as_path() != original) {
        if let Some(candidate) = relocation
            .candidates(other)
            .into_iter()
            .find(|candidate| candidate.is_file())
        {
            found.push((other.clone(), candidate));
        }
    }
    found
}

fn searched(root: &Path, wanted: &[PathBuf]) -> io::Result<(Found, usize)> {
    let catalog = Catalog::scan(root, wanted.iter().map(PathBuf::as_path))?;
    let found = wanted
        .iter()
        .filter_map(|original| {
            let path = catalog.find(original).into_iter().next()?;
            Some((original.clone(), path))
        })
        .collect();
    Ok((found, catalog.unreadable()))
}

fn chosen<T>(chooser: Chooser, near: Option<&Path>, then: impl FnOnce(PathBuf) -> T) -> Chosen<T> {
    let folder = near.and_then(|near| near.ancestors().find(|folder| folder.is_dir()));
    let chooser = match folder {
        Some(folder) => chooser.current_folder(folder),
        None => chooser,
    };
    match chooser.run() {
        Ok(ChooserResponse::Files(paths)) => match paths.into_iter().next() {
            Some(path) => Chosen::Done(then(path)),
            None => Chosen::Cancelled,
        },
        Ok(ChooserResponse::Cancelled) => Chosen::Cancelled,
        Err(trouble) => Chosen::Unasked(trouble.to_string()),
    }
}

impl Animator {
    pub(crate) fn relinking(&self) -> Option<&Relinking> {
        match self.filing.sheet.as_ref()? {
            FileSheet::Relink(relinking) => Some(relinking),
            FileSheet::Recover(_) => None,
        }
    }

    fn relinking_mut(&mut self) -> Option<&mut Relinking> {
        match self.filing.sheet.as_mut()? {
            FileSheet::Relink(relinking) => Some(relinking),
            FileSheet::Recover(_) => None,
        }
    }

    pub(crate) fn locate_reference(&mut self, index: usize) {
        let Some(relinking) = self.relinking_mut().filter(|draft| draft.busy.is_none()) else {
            return;
        };
        let Some(entry) = relinking.entries.get(index) else {
            return;
        };
        let original = entry.reference.path.clone();
        let others = relinking.unresolved();
        relinking.busy = Some(Busy::Locating(index));
        let name = original
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let chooser =
            Chooser::open(tr!("animator.relink.locate_title", name = name.as_str()).to_string())
                .parent(window_identifier())
                .accept_label(tr!("animator.relink.locate_accept").to_string());
        spawn_blocking(
            move || {
                chosen(chooser, original.parent(), |path| {
                    located(&original, path, &others)
                })
            },
            |animator: &mut Animator, chosen: Chosen<Found>| {
                animator.settle_relink(chosen, |relinking, found| {
                    relinking.settle(found);
                    None
                });
            },
        );
    }

    pub(crate) fn search_references(&mut self) {
        let near = self.folder.clone();
        let Some(relinking) = self.relinking_mut().filter(|draft| draft.busy.is_none()) else {
            return;
        };
        let wanted = relinking.unresolved();
        let near = relinking
            .opening
            .document()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or(near);
        relinking.busy = Some(Busy::Searching);
        let chooser = Chooser::open(tr!("animator.relink.search_title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("animator.relink.search_accept").to_string())
            .directory(true);
        spawn_blocking(
            move || {
                chosen(chooser, near.as_deref(), |root| {
                    searched(&root, &wanted).map_err(|error| (root, error))
                })
            },
            |animator: &mut Animator,
             chosen: Chosen<Result<(Found, usize), (PathBuf, io::Error)>>| {
                animator.settle_relink(chosen, |relinking, searched| match searched {
                    Ok((found, unreadable)) => {
                        let found = relinking.settle(found) as u64;
                        Some(match unreadable {
                            0 => tr!("animator.relink.searched", found = found),
                            unreadable => tr!(
                                "animator.relink.searched_unreadable",
                                found = found,
                                unreadable = unreadable as u64
                            ),
                        })
                    }
                    Err((root, error)) => Some(tr!(
                        "animator.relink.unsearchable",
                        folder = root.display().to_string().as_str(),
                        reason = error.to_string().as_str()
                    )),
                });
            },
        );
    }

    fn settle_relink<T>(
        &mut self,
        chosen: Chosen<T>,
        settle: impl FnOnce(&mut Relinking, T) -> Option<Label>,
    ) {
        let Some(relinking) = self.relinking_mut() else {
            skip_view();
            return;
        };
        relinking.busy = None;
        match chosen {
            Chosen::Done(done) => relinking.note = settle(relinking, done),
            Chosen::Cancelled => {}
            Chosen::Unasked(reason) => {
                relinking.note = Some(tr!("animator.relink.unasked", reason = reason.as_str()));
            }
        }
    }

    pub(crate) fn link_references(&mut self) {
        self.finish_relink(true);
    }

    pub(crate) fn open_without_references(&mut self) {
        self.finish_relink(false);
    }

    fn finish_relink(&mut self, linking: bool) {
        if self
            .relinking()
            .is_none_or(|relinking| relinking.busy.is_some())
        {
            return;
        }
        let Some(FileSheet::Relink(relinking)) = self.filing.sheet.take() else {
            return;
        };
        let links = match linking {
            true => relinking.links(),
            false => BTreeMap::new(),
        };
        let Relinking {
            mut scene, opening, ..
        } = *relinking;
        if let Err(error) = scene.relink(&links) {
            self.notice = Some(Label::from(animator_ui::error_chain(&error)));
        }
        self.stage_scene(*scene, opening);
    }
}
