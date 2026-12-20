use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_ui::motion;
use video_editor_project::{Clip, ClipId, Layer, Project};

use crate::timeline::appearing::eased;

const LIT: &str = "video-editor-lit";
const ARRIVE: &str = "video-editor-arrive";
const LEAVE: &str = "video-editor-leave";

#[derive(Debug)]
pub(super) struct Leaving {
    project: Arc<Project>,
    clip: ClipId,
}

impl Leaving {
    pub(super) fn clip(&self) -> ClipId {
        self.clip
    }

    pub(super) fn project(&self) -> &Project {
        &self.project
    }
}

#[derive(Debug, Default)]
pub(super) struct Staging {
    project: Option<Arc<Project>>,
    sync_offsets: BTreeMap<ClipId, i64>,
    selected: Option<Arc<BTreeSet<ClipId>>>,
    toggled: BTreeSet<ClipId>,
    arrived: BTreeSet<ClipId>,
    leaving: Vec<Leaving>,
}

fn ids(layer: Option<&Arc<Layer>>) -> BTreeSet<ClipId> {
    layer
        .map(|layer| layer.clips().iter().map(|clip| clip.id()).collect())
        .unwrap_or_default()
}

fn piece(layer: &Layer, kept: &BTreeSet<ClipId>, at: usize) -> bool {
    let clips = layer.clips();
    let clip = &clips[at];
    let beside = |other: &Clip| kept.contains(&other.id()) && other.source() == clip.source();
    let before = at
        .checked_sub(1)
        .and_then(|before| clips.get(before))
        .is_some_and(|other| other.end() == clip.start() && beside(other));
    let after = clips
        .get(at + 1)
        .is_some_and(|other| other.start() == clip.end() && beside(other));
    before || after
}

impl Staging {
    pub(super) fn observe(&mut self, project: &Arc<Project>, selected: &Arc<BTreeSet<ClipId>>) {
        self.toggled.clear();
        self.arrived.clear();
        if let Some(before) = &self.selected
            && !Arc::ptr_eq(before, selected)
        {
            self.toggled = before.symmetric_difference(selected).copied().collect();
        }
        self.selected = Some(Arc::clone(selected));
        let unchanged = self
            .project
            .as_ref()
            .is_some_and(|before| Arc::ptr_eq(before, project));
        if !unchanged {
            if let Some(before) = self.project.take() {
                self.compare(&before, project);
            }
            self.sync_offsets = project.sync_offsets();
        }
        self.project = Some(Arc::clone(project));
    }

    pub(super) fn sync_offsets(&self) -> &BTreeMap<ClipId, i64> {
        &self.sync_offsets
    }

    fn compare(&mut self, before: &Arc<Project>, project: &Project) {
        let count = before.layers().len().max(project.layers().len());
        let changed: Vec<usize> = (0..count)
            .filter(
                |index| match (before.layers().get(*index), project.layers().get(*index)) {
                    (Some(old), Some(new)) => !Arc::ptr_eq(old, new),
                    _ => true,
                },
            )
            .collect();
        let old: BTreeSet<ClipId> = changed
            .iter()
            .flat_map(|index| ids(before.layers().get(*index)))
            .collect();
        let new: BTreeSet<ClipId> = changed
            .iter()
            .flat_map(|index| ids(project.layers().get(*index)))
            .collect();
        let kept: BTreeSet<ClipId> = old.intersection(&new).copied().collect();
        for index in &changed {
            let Some(layer) = project.layers().get(*index) else {
                continue;
            };
            for (at, clip) in layer.clips().iter().enumerate() {
                if !old.contains(&clip.id()) && !piece(layer, &kept, at) {
                    self.arrived.insert(clip.id());
                }
            }
        }
        self.leaving
            .extend(old.difference(&new).map(|clip| Leaving {
                project: Arc::clone(before),
                clip: *clip,
            }));
    }

    pub(super) fn lit(&self, ctx: &mut PaintCtx<'_>, clip: ClipId, selected: bool) -> f32 {
        let begins = self.toggled.contains(&clip).then_some(!selected);
        eased(ctx, (LIT, clip), selected, begins, motion::COLOR)
    }

    pub(super) fn arrival(&self, ctx: &mut PaintCtx<'_>, clip: ClipId) -> f32 {
        let begins = self.arrived.contains(&clip).then_some(false);
        eased(ctx, (ARRIVE, clip), true, begins, motion::ARRIVAL)
    }

    pub(super) fn departure(&self, ctx: &mut PaintCtx<'_>, clip: ClipId) -> f32 {
        eased(ctx, (LEAVE, clip), false, Some(true), motion::ARRIVAL)
    }

    pub(super) fn leaving(&self) -> &[Leaving] {
        &self.leaving
    }

    pub(super) fn retire(&mut self, done: &[ClipId]) {
        self.leaving.retain(|leaving| !done.contains(&leaving.clip));
    }
}
