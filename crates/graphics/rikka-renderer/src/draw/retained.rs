use std::ops::Range;

use rikka_types::{Point, Rect};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use crate::draw::arena::{Arena, Span};
use crate::draw::batcher::Work;
use crate::draw::chunks::{Chunk, Segment};
use crate::draw::emit::Band;
use crate::draw::extras::{ExtraPool, HeldExtras};
use crate::draw::glyph_refs::GlyphRefs;
use crate::draw::groups::GroupTables;
use crate::draw::moves::Moves;
use crate::draw::occlusion::{cores_of, may_occlude};
use crate::draw::shown::VisibilityTable;
use crate::draw::zooms::Zooms;
use crate::scene::{Change, Changes, Node, NodeId, Rank, Scene, SceneId, Viewer};
use crate::text::atlas::{AtlasKey, GlyphAtlas};
use rikka_gpu::reclaim::Reclaimer;
use rikka_gpu::texture::TextureId;

pub(crate) const UNPLACED: u32 = u32::MAX;

const MEMBERS_IN_DETAIL: u32 = 64;

pub(crate) fn glass_run(scene: &Scene, segments: &[Segment], at: usize) -> Range<usize> {
    let body_at = |index: usize| {
        let Segment::Backdrop { node, .. } = *segments.get(index)? else {
            return None;
        };
        let node = scene.get(node)?;
        Some(node.recipe(scene.offset_of(node.group))?.body)
    };
    let continues = |index: usize| {
        body_at(index)
            .zip(body_at(index + 1))
            .is_some_and(|(body, next)| body.shares_glass(&next))
    };
    let mut run = at..at + 1;
    while run.start > 0 && continues(run.start - 1) {
        run.start -= 1;
    }
    while continues(run.end - 1) {
        run.end += 1;
    }
    run
}

pub(crate) enum Reclaimed {
    Glyphs(Vec<AtlasKey>),
    Instances(SceneId),
}

pub(crate) struct Cover {
    pub(crate) rank: Rank,
    pub(crate) cores: [Rect; 2],
}

#[derive(Debug, Default)]
pub(crate) struct SceneCache {
    pub(crate) changes: Changes,
    pub(crate) retained: Option<RetainedBatch>,
    pub(crate) prepared: Option<PreparedBatch>,
    pub(crate) zooms: Zooms,
}

#[derive(Debug)]
pub(crate) struct PreparedBatch {
    pub(crate) owner: Reclaimer,
    pub(crate) work: Work,
    pub(crate) book_revision: u64,
}

#[derive(Debug)]
pub(crate) struct RetainedBatch {
    owner: Reclaimer,
    scene: SceneId,
    pub(crate) slots: Vec<Slot>,
    pub(crate) arena: Arena,
    pub(crate) chunks: Vec<Chunk>,
    pub(crate) segments: Vec<Segment>,
    pub(crate) placed: Vec<NodeId>,
    pub(crate) groups: GroupTables,
    pub(crate) shown: VisibilityTable,
    pub(crate) captured: VisibilityTable,
    pub(crate) moves: Moves,
    pub(crate) extras: ExtraPool,
    pub(crate) textured: Vec<u32>,
    samples: FxHashMap<u32, Sample>,
    pub(crate) listings: FxHashMap<TextureId, Option<(u32, [u32; 2])>>,
    pub(crate) book_revision: Option<u64>,
    pub(crate) built: bool,
    pub(crate) chunk_at: Vec<u32>,
    pub(crate) next_chunk: u32,
    pub(crate) occluders: Vec<NodeId>,
}

#[derive(Clone, Debug)]
pub(crate) struct Slot {
    pub(crate) generation: u32,
    pub(crate) live: bool,
    pub(crate) queued: bool,
    pub(crate) span: Span,
    pub(crate) band: Band,
    pub(crate) ahead: Band,
    pub(crate) glyphs: GlyphRefs,
    pub(crate) chunk: u32,
    pub(crate) is_glass: bool,
    pub(crate) has_backdrop_segment: bool,
    pub(crate) occludes: bool,
    pub(crate) at: Point,
    pub(crate) clips: HeldExtras,
    sampled: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    users: u32,
    at: u32,
}

impl Default for Slot {
    fn default() -> Self {
        Self {
            generation: 0,
            live: false,
            queued: false,
            span: Span::default(),
            band: Band::default(),
            ahead: Band::default(),
            glyphs: GlyphRefs::default(),
            chunk: UNPLACED,
            is_glass: false,
            has_backdrop_segment: false,
            occludes: false,
            at: Point::ZERO,
            clips: HeldExtras::default(),
            sampled: None,
        }
    }
}

impl SceneCache {
    pub(crate) fn split(
        &mut self,
        owner: &Reclaimer,
        scene: SceneId,
    ) -> (&mut RetainedBatch, &Changes) {
        let fits = self
            .retained
            .as_ref()
            .is_some_and(|retained| retained.owner.same(owner));
        if !fits {
            if let Some(stale) = self.retained.take() {
                stale.release();
            }
            self.retained = Some(RetainedBatch::new(owner.clone(), scene));
        }
        let retained = self.retained.as_mut().expect("retained batch exists");
        (retained, &self.changes)
    }

    pub(crate) fn prepared_by(&self, owner: &Reclaimer, moved: u64) -> bool {
        self.prepared
            .as_ref()
            .is_some_and(|prepared| prepared.owner.same(owner) && prepared.book_revision >= moved)
    }

    pub(crate) fn forget(&mut self, atlas: &mut GlyphAtlas) {
        self.prepared = None;
        if let Some(mut retained) = self.retained.take() {
            let mut keys = Vec::new();
            for slot in &retained.slots {
                keys.extend(slot.glyphs.keys());
            }
            if !keys.is_empty() {
                atlas.release(&keys);
            }
            retained.slots.clear();
        }
    }
}

impl Drop for SceneCache {
    fn drop(&mut self) {
        if let Some(retained) = self.retained.take() {
            retained.release();
        }
    }
}

impl RetainedBatch {
    fn new(owner: Reclaimer, scene: SceneId) -> Self {
        Self {
            owner,
            scene,
            slots: Vec::new(),
            arena: Arena::default(),
            chunks: Vec::new(),
            segments: Vec::new(),
            placed: Vec::new(),
            groups: GroupTables::default(),
            shown: VisibilityTable::default(),
            captured: VisibilityTable::default(),
            moves: Moves::default(),
            extras: ExtraPool::default(),
            textured: Vec::new(),
            samples: FxHashMap::default(),
            listings: FxHashMap::default(),
            book_revision: None,
            built: false,
            chunk_at: Vec::new(),
            next_chunk: 0,
            occluders: Vec::new(),
        }
    }

    fn release(mut self) {
        let mut keys = Vec::new();
        for slot in self.slots.drain(..) {
            keys.extend(slot.glyphs.keys());
        }
        if !keys.is_empty() {
            self.owner.route(Reclaimed::Glyphs(keys));
        }
        self.owner.route(Reclaimed::Instances(self.scene));
    }

    pub(crate) fn slot(&mut self, id: NodeId) -> &mut Slot {
        let index = id.index as usize;
        if self.slots.len() <= index {
            self.slots.resize_with(index + 1, Slot::default);
        }
        let slot = &mut self.slots[index];
        if !slot.live || slot.generation != id.generation {
            *slot = Slot {
                generation: id.generation,
                live: true,
                ..Slot::default()
            };
        }
        slot
    }

    pub(crate) fn prefetch(&self, id: NodeId) {
        if let Some(slot) = self.slots.get(id.index as usize) {
            rikka_simd::prefetch(slot, size_of::<Slot>());
        }
    }

    pub(crate) fn tracked_slot(&mut self, id: NodeId) -> Option<&mut Slot> {
        self.slots
            .get_mut(id.index as usize)
            .filter(|slot| slot.live && slot.generation == id.generation)
    }

    pub(crate) fn holds(&self, id: NodeId) -> Option<&Slot> {
        self.slots
            .get(id.index as usize)
            .filter(|slot| slot.live && slot.generation == id.generation)
    }

    pub(crate) fn has_samples(&self) -> bool {
        !self.samples.is_empty()
    }

    pub(crate) fn resample(&mut self, id: NodeId, now: Option<u32>) {
        let Some(slot) = self.tracked_slot(id) else {
            return;
        };
        let was = std::mem::replace(&mut slot.sampled, now);
        if was == now {
            return;
        }
        if let Some(texture) = was
            && let Some(sample) = self.samples.get_mut(&texture)
        {
            sample.users -= 1;
            if sample.users == 0 {
                let at = sample.at as usize;
                self.samples.remove(&texture);
                self.textured.swap_remove(at);
                if let Some(moved) = self.textured.get(at) {
                    self.samples
                        .get_mut(moved)
                        .expect("sampled texture is counted")
                        .at = at as u32;
                }
            }
        }
        if let Some(texture) = now {
            let fresh = self.textured.len() as u32;
            let sample = self.samples.entry(texture).or_insert(Sample {
                users: 0,
                at: fresh,
            });
            if sample.users == 0 {
                self.textured.push(texture);
            }
            sample.users += 1;
        }
    }

    pub(crate) fn forget_samples(&mut self) {
        self.samples.clear();
        self.textured.clear();
        for slot in &mut self.slots {
            slot.sampled = None;
        }
    }

    pub(crate) fn show(&mut self, place: u32, node: &Node) {
        self.shown.set(place, node.seen_by(Viewer::Screen));
        self.captured.set(place, node.seen_by(Viewer::Capture));
    }

    pub(crate) fn hide(&mut self, place: u32) {
        self.shown.set(place, false);
        self.captured.set(place, false);
    }

    pub(crate) fn track_occluder(&mut self, id: NodeId, node: &Node) {
        let occludes = may_occlude(node);
        let slot = self.slot(id);
        if slot.occludes == occludes {
            return;
        }
        slot.occludes = occludes;
        match occludes {
            true => self.occluders.push(id),
            false => self.remove_occluder(id),
        }
    }

    pub(crate) fn untrack_occluder(&mut self, id: NodeId) {
        if let Some(slot) = self.tracked_slot(id)
            && std::mem::take(&mut slot.occludes)
        {
            self.remove_occluder(id);
        }
    }

    fn remove_occluder(&mut self, id: NodeId) {
        if let Some(pos) = self.occluders.iter().position(|occluder| *occluder == id) {
            self.occluders.swap_remove(pos);
        }
    }

    pub(crate) fn reindex(&mut self) {
        self.chunk_at.clear();
        let reach = self
            .chunks
            .iter()
            .map(|chunk| chunk.id + 1)
            .max()
            .unwrap_or(0);
        self.chunk_at.resize(reach as usize, UNPLACED);
        for (at, chunk) in self.chunks.iter().enumerate() {
            self.chunk_at[chunk.id as usize] = at as u32;
        }
        self.next_chunk = self.next_chunk.max(reach);
    }

    pub(crate) fn reindex_from(&mut self, first: usize) {
        for at in first..self.chunks.len() {
            let id = self.chunks[at].id as usize;
            if self.chunk_at.len() <= id {
                self.chunk_at.resize(id + 1, UNPLACED);
            }
            self.chunk_at[id] = at as u32;
        }
    }

    pub(crate) fn chunk_index(&self, id: u32) -> Option<usize> {
        self.chunk_at
            .get(id as usize)
            .filter(|at| **at != UNPLACED)
            .map(|at| *at as usize)
    }

    pub(crate) fn covers(&self, scene: &Scene, changes: &[Change]) -> SmallVec<[Cover; 4]> {
        self.occluders
            .iter()
            .filter_map(|id| {
                let slot = self.holds(*id)?;
                let drawn = !slot.is_glass && slot.chunk != UNPLACED && slot.span.count > 0;
                let node = scene.get(*id).filter(|_| drawn)?;
                let (rank, bounds) = (node.rank(), scene.bounds_of(node));
                let hides_something = changes
                    .iter()
                    .any(|change| change.depth.lies_below(rank) && change.rect.intersects(&bounds));
                let cores = cores_of(scene, node).filter(|_| hides_something)?;
                Some(Cover { rank, cores })
            })
            .collect()
    }

    pub(crate) fn painted_from(
        &self,
        scene: &Scene,
        backdrop: NodeId,
        into: &mut Vec<Rect>,
    ) -> bool {
        let Some(at) = self.segments.iter().position(
            |segment| matches!(segment, Segment::Backdrop { node, .. } if *node == backdrop),
        ) else {
            return false;
        };
        for segment in &self.segments[glass_run(scene, &self.segments, at).start..] {
            match *segment {
                Segment::Draw { first, count } => {
                    for chunk in &self.chunks[first as usize..(first + count) as usize] {
                        let (from, to) = chunk.members;
                        match to - from <= MEMBERS_IN_DETAIL {
                            true => into.extend(
                                self.placed[from as usize..to as usize]
                                    .iter()
                                    .filter(|id| {
                                        self.holds(**id).is_some_and(|slot| slot.chunk == chunk.id)
                                    })
                                    .filter_map(|id| scene.get(*id))
                                    .filter(|node| node.paints())
                                    .map(|node| scene.bounds_of(node))
                                    .filter(|bounds| !bounds.is_empty()),
                            ),
                            false if !chunk.bounds.is_empty() => into.push(chunk.bounds),
                            false => {}
                        }
                    }
                }
                Segment::Backdrop { node, .. } => {
                    if let Some(node) = scene.get(node).filter(|node| node.paints()) {
                        into.push(scene.bounds_of(node));
                    }
                }
                Segment::Capture { region } => into.push(region),
                Segment::Fade { .. } => {}
            }
        }
        true
    }

    pub(crate) fn chunk_summary(&self, scene: &Scene, chunk: usize) -> (Rect, bool) {
        let entry = self.chunks[chunk];
        let (from, to) = entry.members;
        let mut bounds = Rect::ZERO;
        let mut has_textured = false;
        for &id in &self.placed[from as usize..to as usize] {
            if !self.holds(id).is_some_and(|slot| slot.chunk == entry.id) {
                continue;
            }
            let Some(node) = scene.get(id).filter(|node| node.paints()) else {
                continue;
            };
            has_textured |= node.is_textured();
            let painted = scene.bounds_of(node);
            if !painted.is_empty() {
                bounds = match bounds.is_empty() {
                    true => painted,
                    false => bounds.union(&painted),
                };
            }
        }
        (bounds, has_textured)
    }
}
