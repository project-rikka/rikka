use std::ops::Range;
use std::sync::Arc;

use rikka_types::Point;

use crate::draw::arena::Span;
use crate::draw::chunks::{Chunk, Run, Segment, too_scattered, too_scattered_to_place};
use crate::draw::emit::{
    Band, ahead_band, collect_ahead_keys, emit_node, glass_instance, resident_band, shown_band,
};
use crate::draw::fades::{Fades, reframe, update_fades};
use crate::draw::groups::GroupTables;
use crate::draw::instance::{GpuGroupClip, GpuInstance, KIND_TEXTURED};
use crate::draw::retained::{RetainedBatch, SceneCache, UNPLACED};
use crate::draw::shown::VisibilityTable;
use crate::draw::zooms::{Phase, Zooms};
use crate::scene::{
    BOUNDS, CONTENT, Dirt, INVISIBLE, LAYER, MOVED, NEW, Node, NodeId, RANKED, SHIFTED, SHOWN,
    Scene, Shape,
};
use rikka_gpu::error::Result;
use rikka_gpu::texture::TextureBook;

use super::Batcher;
use super::output::{Ledgered, Work};
use super::sources::Sources;

#[derive(Clone, Copy, Debug)]
pub(super) enum Reach {
    Fresh(usize, usize),
    Unchanged,
}

#[derive(Default)]
struct Emission {
    emitted: usize,
    restructure: bool,
}

#[derive(Default)]
struct Applied {
    walked: usize,
    restructure: bool,
    restacked: bool,
}

#[derive(Clone, Copy)]
enum Layout {
    Kept,
    Local(usize),
    Whole,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Placing {
    Placed,
    Overgrown,
    Unplaceable,
}

struct Splice {
    nodes: Range<usize>,
    chunks: Range<usize>,
    from_start: bool,
}

const PLACED_SLACK: usize = 1024;

fn pack(scene: &Scene, retained: &mut RetainedBatch) {
    let RetainedBatch { slots, arena, .. } = retained;
    let mut order: Vec<Span> = Vec::new();
    let mut at: Vec<usize> = Vec::new();
    for id in scene.settled_order() {
        let index = id.index as usize;
        if let Some(slot) = slots
            .get(index)
            .filter(|slot| slot.live && slot.generation == id.generation && slot.span.room > 0)
        {
            order.push(slot.span);
            at.push(index);
        }
    }
    arena.compact(order.iter_mut());
    for (span, index) in order.into_iter().zip(at) {
        slots[index].span = span;
    }
}

pub(super) fn offsets(tables: &GroupTables) -> Ledgered<'_, [f32; 2]> {
    Ledgered {
        data: &tables.offsets,
        ledger: &tables.offset_ledger,
    }
}

pub(super) fn clips(tables: &GroupTables) -> Ledgered<'_, GpuGroupClip> {
    Ledgered {
        data: &tables.clips,
        ledger: &tables.clip_ledger,
    }
}

fn textured(instances: &[GpuInstance]) -> impl Iterator<Item = u32> + '_ {
    instances
        .iter()
        .filter(|instance| instance.kind() == KIND_TEXTURED)
        .map(|instance| instance.tex)
}

fn is_glass(node: &Node) -> bool {
    node.backdrop.is_some() && node.shape.fills_interior()
}

fn drawn_texture(scene: &Scene, retained: &RetainedBatch, id: NodeId) -> Option<u32> {
    if !scene.get(id).is_some_and(Node::paints) {
        return None;
    }
    let span = retained
        .holds(id)
        .filter(|slot| slot.chunk != UNPLACED)?
        .span;
    let at = span.first as usize;
    textured(&retained.arena.data[at..at + span.count as usize]).next()
}

fn resample(scene: &Scene, retained: &mut RetainedBatch, id: NodeId) {
    let drawn = drawn_texture(scene, retained, id);
    retained.resample(id, drawn);
}

impl Batcher {
    pub(super) fn prepare_retained(
        &mut self,
        scene: &mut Scene,
        cache: &mut SceneCache,
        zooms: &mut Zooms,
        sources: &mut Sources<'_>,
    ) -> Result<Work> {
        if cache.changes.reset {
            cache.forget(&mut sources.atlas.lock());
        }
        let (retained, changes) = cache.split(sources.owner, scene.id());
        let fresh = !retained.built;
        let mut restructure = fresh || changes.resequenced;
        let mut restacked = changes.restacked_layers;
        self.open_frame(retained);
        self.remove_nodes(retained, &changes.removed);
        if fresh {
            self.queue_all(scene, retained);
        }
        let applied = self.apply_changes(scene, retained, &changes.nodes, restructure);
        let mut walked = applied.walked;
        restructure |= applied.restructure;
        restacked |= applied.restacked;
        self.requeue_relisted(scene, retained, sources.book);
        self.queue_zoom_ticks(scene, retained, zooms);

        self.route_queued(scene, retained, zooms, sources);
        self.draw_ahead(sources);
        if let Err(error) = self.hold_glyphs(sources) {
            sources.atlas.lock().release(&self.dropped);
            return Err(error);
        }

        let emission = self.emit_queued(scene, retained, sources.book);
        restructure |= emission.restructure;
        if !self.dropped.is_empty() {
            sources.atlas.lock().release(&self.dropped);
        }

        let layout = match (restructure, restacked) {
            (true, _) => Layout::Whole,
            (false, true) => self
                .relayout_locally(scene, retained, &changes.nodes)
                .map_or(Layout::Whole, Layout::Local),
            (false, false) => Layout::Kept,
        };
        let placing = match layout {
            Layout::Whole => Placing::Unplaceable,
            Layout::Local(local) => {
                walked += local;
                self.place_inserted(scene, retained)
            }
            Layout::Kept => self.place_inserted(scene, retained),
        };
        restructure = placing != Placing::Placed;
        match placing {
            Placing::Placed => self.refresh_stale_chunks(scene, retained, changes.faded_layers),
            Placing::Overgrown => walked += self.relayout_retained(scene, retained, true),
            Placing::Unplaceable => walked += self.relayout_retained(scene, retained, false),
        }
        let placed = retained.placed.len();
        let relaid = matches!(layout, Layout::Local(_));
        self.resample_textures(scene, retained, &changes.nodes, restructure, relaid);
        retained.groups.refresh(
            scene,
            &changes.moved_groups,
            &changes.reclipped_groups,
            fresh || changes.reset,
        );
        retained.built = true;
        let work = Work {
            walked,
            emitted: emission.emitted,
            reused: placed.saturating_sub(emission.emitted),
            restructured: restructure,
        };
        Ok(work)
    }

    fn open_frame(&mut self, retained: &mut RetainedBatch) {
        retained.arena.ledger.open(retained.arena.data.len());
        retained.groups.open();
        retained.shown.ledger.open(retained.shown.words.len());
        retained.captured.ledger.open(retained.captured.words.len());
        retained.moves.ledger.open(retained.moves.offsets.len());
        retained.extras.open();
        self.queue.clear();
        self.stale.clear();
        self.dropped.clear();
        self.arrivals.clear();
        self.lifted = false;
        self.reframed.clear();
        self.vacated.clear();
    }

    fn resample_textures(
        &self,
        scene: &Scene,
        retained: &mut RetainedBatch,
        changed: &[(NodeId, Dirt)],
        restructured: bool,
        relaid: bool,
    ) {
        if !scene.has_textures() {
            if retained.has_samples() {
                retained.forget_samples();
            }
            return;
        }
        if restructured {
            retained.forget_samples();
            for id in scene.textured() {
                resample(scene, retained, id);
            }
            return;
        }
        let restacked = match relaid {
            true => LAYER,
            false => 0,
        };
        let shown = changed
            .iter()
            .filter(|(_, dirt)| dirt & (SHOWN | restacked) != 0)
            .map(|(id, _)| id);
        for &id in self.queue.iter().chain(&self.arrivals).chain(shown) {
            resample(scene, retained, id);
        }
    }

    fn remove_nodes(&mut self, retained: &mut RetainedBatch, removed: &[NodeId]) {
        for id in removed {
            retained.resample(*id, None);
            retained.untrack_occluder(*id);
            let Some(slot) = retained.tracked_slot(*id) else {
                continue;
            };
            let (span, chunk) = (slot.span, slot.chunk);
            let mut held = std::mem::take(&mut slot.clips);
            slot.glyphs.release(&mut self.dropped);
            slot.live = false;
            retained.extras.release(&mut held);
            let place = VisibilityTable::place(id.index);
            retained.arena.clear(span);
            retained.arena.release(span);
            retained.hide(place);
            retained.moves.set(place, [0.0; 2]);
            if chunk != UNPLACED {
                self.stale.push(chunk);
            }
        }
    }

    fn queue_all(&mut self, scene: &Scene, retained: &mut RetainedBatch) {
        for &id in scene.settled_order() {
            if let Some(node) = scene.get(id) {
                retained.track_occluder(id, node);
            }
            retained.slot(id).queued = true;
            self.queue.push(id);
        }
    }

    fn apply_changes(
        &mut self,
        scene: &Scene,
        retained: &mut RetainedBatch,
        nodes: &[(NodeId, Dirt)],
        relaying: bool,
    ) -> Applied {
        let mut applied = Applied::default();
        for &(id, dirt) in nodes {
            let Some(node) = scene.get(id) else { continue };
            applied.walked += 1;
            retained.track_occluder(id, node);
            if dirt & RANKED != 0 && !relaying {
                applied.restructure |= self.lift_reranked(retained, id, node);
            }
            let mut emit = dirt & (NEW | CONTENT) != 0;
            if emit {
                retained.slot(id).ahead = Band::default();
            }
            applied.restacked |= dirt & LAYER != 0;
            applied.restructure |= self.note_segment_change(retained, id, node, dirt);
            if dirt & SHOWN != 0 {
                applied.restructure |= self.note_visibility_change(retained, id, node);
            }
            if dirt & (BOUNDS | SHIFTED) != 0 && self.note_bounds_change(scene, retained, id, node)
            {
                emit = true;
            }
            if dirt & MOVED != 0 && !emit && !retained.relocate(id, node) {
                emit = true;
            }
            let slot = retained.slot(id);
            if emit && !slot.queued {
                slot.queued = true;
                self.queue.push(id);
            }
        }
        applied
    }

    fn note_segment_change(
        &mut self,
        retained: &mut RetainedBatch,
        id: NodeId,
        node: &Node,
        dirt: Dirt,
    ) -> bool {
        let slot = retained.slot(id);
        let was_glass = slot.is_glass;
        let has_segment = slot.has_backdrop_segment;
        if node.layer.is_none() && node.backdrop.is_none() && !was_glass {
            return false;
        }
        if dirt & (NEW | CONTENT | BOUNDS | SHIFTED | MOVED | SHOWN) != 0 {
            self.reframed.push(id);
        }
        has_segment != (is_glass(node) && node.paints())
    }

    fn lift_reranked(&mut self, retained: &mut RetainedBatch, id: NodeId, node: &Node) -> bool {
        let slot = retained.slot(id);
        let (span, chunk) = (slot.span, slot.chunk);
        if chunk == UNPLACED || span.room == 0 {
            return false;
        }
        if node.layer.is_some() || slot.has_backdrop_segment || is_glass(node) {
            return true;
        }
        let lifted = retained.arena.relocate(span);
        let slot = retained.slot(id);
        slot.span = lifted;
        slot.chunk = UNPLACED;
        self.stale.push(chunk);
        self.arrivals.push(id);
        self.lifted = true;
        false
    }

    fn note_visibility_change(
        &mut self,
        retained: &mut RetainedBatch,
        id: NodeId,
        node: &Node,
    ) -> bool {
        let slot = retained.slot(id);
        let restructure = match slot.chunk {
            UNPLACED => slot.span.room > 0,
            chunk => {
                self.stale.push(chunk);
                false
            }
        };
        retained.show(VisibilityTable::place(id.index), node);
        restructure
    }

    fn note_bounds_change(
        &mut self,
        scene: &Scene,
        retained: &mut RetainedBatch,
        id: NodeId,
        node: &Node,
    ) -> bool {
        let slot = retained.slot(id);
        if slot.chunk != UNPLACED {
            self.stale.push(slot.chunk);
        }
        matches!(node.shape, Shape::Text(_)) && !slot.band.covers(shown_band(scene, node))
    }

    fn queue_zoom_ticks(
        &mut self,
        scene: &mut Scene,
        retained: &mut RetainedBatch,
        zooms: &mut Zooms,
    ) {
        for &id in zooms.tick() {
            if let Some(slot) = retained.tracked_slot(id)
                && !slot.queued
            {
                slot.queued = true;
                self.queue.push(id);
            }
            scene.damage_node(id);
        }
    }

    fn sort_queue(&mut self, scene: &Scene) {
        self.ranked.clear();
        self.ranked.extend(
            self.queue
                .iter()
                .map(|id| (scene.get(*id).map(Node::rank), *id)),
        );
        self.ranked.sort_unstable_by_key(|(rank, _)| *rank);
        self.queue.clear();
        self.queue.extend(self.ranked.iter().map(|(_, id)| *id));
    }

    fn route_queued(
        &mut self,
        scene: &Scene,
        retained: &mut RetainedBatch,
        zooms: &mut Zooms,
        sources: &Sources<'_>,
    ) {
        self.keys.clear();
        self.reach.clear();
        self.ahead.clear();
        self.sort_queue(scene);
        let queue = std::mem::take(&mut self.queue);
        for (at, &id) in queue.iter().enumerate() {
            prefetch_ahead(scene, retained, &queue[at + 1..]);
            let Some(node) = scene.get(id).filter(|node| node.draws()) else {
                continue;
            };
            let shown = shown_band(scene, node);
            let band = match &node.shape {
                Shape::Text(paint) if zooms.is_settled(id, paint.scale) => resident_band(
                    scene,
                    node,
                    shown,
                    sources.routing,
                    &mut self.rows,
                    sources.atlas,
                ),
                _ => shown,
            };
            retained.slot(id).band = band;
            let from = self.keys.len();
            let phase = self.collect_routes(zooms, id, node, band, sources);
            let ahead = match phase {
                Phase::Settled => ahead_band(scene, node),
                _ => Band::default(),
            };
            let prefetched = std::mem::replace(&mut retained.slot(id).ahead, ahead);
            collect_ahead_keys(
                &mut self.ahead,
                node,
                [band, prefetched],
                ahead,
                sources.routing,
            );
            let to = self.keys.len();
            let reach = match retained.slot(id).glyphs.matches(&self.keys[from..to]) {
                true => {
                    self.keys.truncate(from);
                    Reach::Unchanged
                }
                false => Reach::Fresh(from, to),
            };
            self.reach.push((id, reach));
        }
        self.queue = queue;
    }

    fn emit_queued(
        &mut self,
        scene: &Scene,
        retained: &mut RetainedBatch,
        book: &TextureBook,
    ) -> Emission {
        let mut reach = self.reach.iter().peekable();
        let mut emission = Emission::default();
        for (at, &id) in self.queue.iter().enumerate() {
            prefetch_ahead(scene, retained, &self.queue[at + 1..]);
            let Some(node) = scene.get(id) else { continue };
            let fresh = match reach.next_if(|(at, _)| *at == id) {
                Some((_, Reach::Fresh(from, to))) => Some((*from, *to)),
                Some((_, Reach::Unchanged)) => None,
                None => Some((0, 0)),
            };
            let slot = retained.slot(id);
            slot.queued = false;
            if let Some((from, to)) = fresh {
                slot.glyphs.retain(
                    &self.keys[from..to],
                    &self.glyphs[from..to],
                    &mut self.dropped,
                );
            }
            let (span, chunk, band) = (slot.span, slot.chunk, slot.band);
            let mut held = slot.clips;
            let clips = retained.extras.hold(&mut held, node);
            retained.slot(id).clips = held;
            let place = VisibilityTable::place(id.index);
            retained.show(place, node);
            self.scratch.clear();
            if node.draws() {
                match is_glass(node) {
                    true => self.scratch.push(glass_instance(node, clips)),
                    false => emit_node(
                        &mut self.scratch,
                        node,
                        book,
                        retained.slot(id).glyphs.refs(),
                        band,
                        clips,
                    ),
                }
            }
            for instance in &mut self.scratch {
                instance.shown = place;
            }
            let written = match self.scratch.is_empty() {
                true if span.room == 0 => continue,
                true => {
                    retained.slot(id).span = retained.arena.clear(span);
                    if chunk != UNPLACED {
                        self.stale.push(chunk);
                    }
                    continue;
                }
                false => retained.arena.write(span, &self.scratch),
            };
            emission.emitted += 1;
            retained.slot(id).span = written.span;
            retained.slot(id).at = Point::new(node.rect.min_x(), node.rect.min_y());
            retained.moves.set(place, [0.0; 2]);
            if chunk != UNPLACED {
                self.stale.push(chunk);
            }
            if written.moved || chunk == UNPLACED {
                match !is_glass(node) {
                    true => {
                        if written.moved && span.room > 0 {
                            self.vacated.push(span);
                        }
                        retained.slot(id).chunk = UNPLACED;
                        self.arrivals.push(id);
                    }
                    false => emission.restructure = true,
                }
            }
        }
        emission
    }

    fn relayout_retained(
        &mut self,
        scene: &mut Scene,
        retained: &mut RetainedBatch,
        overgrown: bool,
    ) -> usize {
        if overgrown {
            pack(scene, retained);
            return self.lay_out(scene, retained);
        }
        let mut walked = self.lay_out(scene, retained);
        if too_scattered(
            retained.chunks.len(),
            retained.segments.len(),
            retained.arena.used,
        ) || retained.arena.is_fragmented()
        {
            pack(scene, retained);
            walked += self.lay_out(scene, retained);
        }
        walked
    }

    fn refresh_stale_chunks(
        &mut self,
        scene: &mut Scene,
        retained: &mut RetainedBatch,
        faded_layers: bool,
    ) {
        for chunk in &mut self.stale {
            *chunk = retained
                .chunk_index(*chunk)
                .map_or(UNPLACED, |at| at as u32);
        }
        self.stale.sort_unstable();
        self.stale.dedup();
        for &chunk in &self.stale {
            let at = chunk as usize;
            if at < retained.chunks.len() {
                let (bounds, has_textured) = retained.chunk_summary(scene, at);
                retained.chunks[at].bounds = bounds;
                retained.chunks[at].has_textured = has_textured;
            }
        }
        reframe(scene, &mut retained.segments, &self.reframed);
        if faded_layers {
            update_fades(scene, &mut retained.segments);
        }
    }

    fn place_inserted(&mut self, scene: &mut Scene, retained: &mut RetainedBatch) -> Placing {
        for span in self.vacated.drain(..) {
            retained.arena.clear(span);
        }
        if retained.placed.len() > 2 * scene.settled_order().len() + PLACED_SLACK {
            return Placing::Unplaceable;
        }
        if !self.arrivals.is_empty() {
            scene.index_order();
        }
        if self.lifted {
            self.sort_arrivals(scene);
        }
        for &id in &self.arrivals {
            if retained
                .holds(id)
                .is_some_and(|slot| slot.chunk != UNPLACED)
            {
                continue;
            }
            if !retained.place(scene, id) {
                return Placing::Unplaceable;
            }
        }
        match too_scattered_to_place(
            retained.chunks.len(),
            retained.segments.len(),
            retained.arena.used,
        ) {
            true => Placing::Overgrown,
            false => Placing::Placed,
        }
    }

    fn sort_arrivals(&mut self, scene: &Scene) {
        self.ranked.clear();
        self.ranked.extend(
            self.arrivals
                .iter()
                .map(|id| (scene.get(*id).map(Node::rank), *id)),
        );
        self.ranked.sort_unstable_by_key(|(rank, _)| *rank);
        self.arrivals.clear();
        self.arrivals.extend(self.ranked.iter().map(|(_, id)| *id));
    }

    fn requeue_relisted(
        &mut self,
        scene: &Scene,
        retained: &mut RetainedBatch,
        book: &TextureBook,
    ) {
        let revision = book.revision();
        if retained.book_revision == Some(revision) {
            return;
        }
        retained.book_revision = Some(revision);
        for (texture, users) in scene.texture_uses() {
            let now = book.get(texture).map(|listing| listing.drawn_as());
            if retained.listings.insert(texture, now) == Some(now) {
                continue;
            }
            for &id in users {
                let Some(slot) = retained.tracked_slot(id) else {
                    continue;
                };
                if !slot.queued {
                    slot.queued = true;
                    self.queue.push(id);
                }
            }
        }
        retained
            .listings
            .retain(|texture, _| scene.uses_texture(*texture));
    }

    fn lay_out(&mut self, scene: &mut Scene, retained: &mut RetainedBatch) -> usize {
        self.fades.reset();
        retained.placed.clear();
        let mut chunks = std::mem::take(&mut retained.chunks);
        let mut segments = std::mem::take(&mut retained.segments);
        chunks.clear();
        segments.clear();
        let order = scene.settled_order();
        let walked = lay_out_into(
            &mut self.fades,
            scene,
            retained,
            order,
            &mut chunks,
            &mut segments,
        );
        retained.chunks = chunks;
        retained.segments = segments;
        self.fades.settle_bounds(scene);
        retained.next_chunk = 0;
        retained.reindex();
        walked
    }

    fn relayout_locally(
        &mut self,
        scene: &mut Scene,
        retained: &mut RetainedBatch,
        changed: &[(NodeId, Dirt)],
    ) -> Option<usize> {
        scene.index_order();
        let splice = match self.find_splice(scene, retained, changed) {
            Affected::Nothing => return Some(0),
            Affected::Everything => return None,
            Affected::Within(splice) => splice,
        };
        let mut chunks = std::mem::take(&mut self.local_chunks);
        let mut segments = std::mem::take(&mut self.local_segments);
        chunks.clear();
        segments.clear();
        self.fades.reset();
        let order = &scene.settled_order()[splice.nodes.clone()];
        let walked = lay_out_into(
            &mut self.fades,
            scene,
            retained,
            order,
            &mut chunks,
            &mut segments,
        );
        let base = retained.next_chunk;
        for chunk in &mut chunks {
            chunk.id += base;
        }
        for &id in order {
            if let Some(slot) = retained.tracked_slot(id)
                && slot.chunk != UNPLACED
            {
                slot.chunk += base;
            }
        }
        retained.next_chunk += chunks.len() as u32;
        self.splice_segments(retained, &splice, &segments, chunks.len());
        retained
            .chunks
            .splice(splice.chunks.clone(), chunks.drain(..));
        retained.reindex();
        self.fades.widen_bounds(scene);
        self.local_chunks = chunks;
        self.local_segments = segments;
        Some(walked)
    }

    fn find_splice(
        &mut self,
        scene: &Scene,
        retained: &RetainedBatch,
        changed: &[(NodeId, Dirt)],
    ) -> Affected {
        let order = scene.settled_order();
        let mut reach: Option<(usize, usize)> = None;
        for &(id, dirt) in changed {
            if dirt & LAYER == 0 {
                continue;
            }
            let Some(node) = scene.get(id) else { continue };
            let Some(at) = scene.order_position(id, node) else {
                return Affected::Everything;
            };
            reach = Some(reach.map_or((at, at), |(low, high)| (low.min(at), high.max(at))));
        }
        let Some((low, high)) = reach else {
            return Affected::Nothing;
        };
        if retained.chunks.is_empty() {
            return Affected::Everything;
        }
        let surface = &mut self.surface;
        surface.clear();
        surface.resize(retained.chunks.len(), false);
        let mut depth = 0usize;
        for segment in &retained.segments {
            match *segment {
                Segment::Capture { .. } => depth += 1,
                Segment::Fade { .. } => depth = depth.saturating_sub(1),
                Segment::Draw { first, count } => {
                    surface[first as usize..(first + count) as usize].fill(depth == 0);
                }
                Segment::Backdrop { .. } => {}
            }
        }
        let chunk_of = |id: NodeId| {
            retained
                .holds(id)
                .filter(|slot| slot.chunk != UNPLACED)
                .and_then(|slot| retained.chunk_index(slot.chunk))
        };
        let mut opening = None;
        let mut below = low + 1;
        while let Some(at) = order[..below]
            .iter()
            .rposition(|id| chunk_of(*id).is_some_and(|chunk| surface[chunk]))
        {
            let chunk = chunk_of(order[at]).expect("position holds a placed node");
            let (from, to) = retained.chunks[chunk].members;
            let owner = retained.chunks[chunk].id;
            let Some(first) = retained.placed[from as usize..to as usize]
                .iter()
                .filter(|id| retained.holds(**id).is_some_and(|slot| slot.chunk == owner))
                .filter_map(|id| {
                    scene
                        .get(*id)
                        .and_then(|node| scene.order_position(*id, node))
                })
                .min()
            else {
                return Affected::Everything;
            };
            if !fades_across(scene, retained, order, first) {
                opening = Some((first, chunk));
                break;
            }
            below = first;
        }
        let (first_node, first_chunk) = opening.unwrap_or((0, 0));
        let mut highest = first_chunk;
        let mut closing = None;
        for (at, id) in order.iter().enumerate().skip(first_node) {
            let Some(chunk) = chunk_of(*id) else { continue };
            if at > high
                && chunk > highest
                && surface[chunk]
                && !fades_across(scene, retained, order, at)
            {
                closing = Some((at, chunk));
                break;
            }
            highest = highest.max(chunk);
        }
        let (end_node, end_chunk) = closing.unwrap_or((order.len(), retained.chunks.len()));
        if (end_node - first_node) * 2 > order.len() {
            return Affected::Everything;
        }
        Affected::Within(Splice {
            nodes: first_node..end_node,
            chunks: first_chunk..end_chunk,
            from_start: opening.is_none(),
        })
    }

    fn splice_segments(
        &mut self,
        retained: &mut RetainedBatch,
        splice: &Splice,
        local: &[Segment],
        local_chunks: usize,
    ) {
        let chunks = retained.chunks.len();
        let (start, end) = (splice.chunks.start, splice.chunks.end);
        let holding = |chunk: usize| {
            retained.segments.iter().position(|segment| {
                matches!(segment, Segment::Draw { first, count }
                    if (*first as usize..(*first + *count) as usize).contains(&chunk))
            })
        };
        let spliced = &mut self.spliced;
        spliced.clear();
        let head = match splice.from_start {
            true => 0,
            false => {
                let at = holding(start).expect("a placed chunk is drawn by a segment");
                if let Segment::Draw { first, .. } = retained.segments[at]
                    && (first as usize) < start
                {
                    spliced.push(Segment::Draw {
                        first,
                        count: start as u32 - first,
                    });
                }
                at
            }
        };
        spliced.extend(local.iter().map(|segment| match *segment {
            Segment::Draw { first, count } => Segment::Draw {
                first: first + start as u32,
                count,
            },
            other => other,
        }));
        let tail = match end < chunks {
            true => {
                let at = holding(end).expect("a placed chunk is drawn by a segment");
                if let Segment::Draw { first, count } = retained.segments[at] {
                    spliced.push(Segment::Draw {
                        first: (start + local_chunks) as u32,
                        count: first + count - end as u32,
                    });
                }
                at + 1
            }
            false => retained.segments.len(),
        };
        let shift = local_chunks as i64 - (end - start) as i64;
        for segment in &mut retained.segments[tail..] {
            if let Segment::Draw { first, .. } = segment {
                *first = (*first as i64 + shift) as u32;
            }
        }
        retained.segments.splice(head..tail, spliced.drain(..));
    }
}

enum Affected {
    Nothing,
    Within(Splice),
    Everything,
}

fn fades_across(scene: &Scene, retained: &RetainedBatch, order: &[NodeId], at: usize) -> bool {
    let entering = |id: &NodeId| {
        let node = scene.get(*id)?;
        let slot = retained.holds(*id)?;
        let chain = scene.layer_chain(node.layer);
        let enters = slot.span.room > 0
            && (node.paints() || node.layer.is_none())
            && chain.iter().all(|(_, opacity)| *opacity > INVISIBLE);
        enters.then_some(((node.z, node.stack), chain))
    };
    let (Some((before, outer)), Some((after, inner))) = (
        order[..at].iter().rev().find_map(entering),
        order[at..].iter().find_map(entering),
    ) else {
        return false;
    };
    before == after
        && outer
            .iter()
            .zip(inner)
            .take_while(|((left, _), (right, _))| left == right)
            .any(|((_, opacity), _)| *opacity < 1.0)
}

fn lay_out_into(
    fades: &mut Fades,
    scene: &Scene,
    retained: &mut RetainedBatch,
    order: &[NodeId],
    chunks: &mut Vec<Chunk>,
    segments: &mut Vec<Segment>,
) -> usize {
    let mut run = Run::default();
    let mut walked = 0;
    for &id in order {
        let Some(node) = scene.get(id) else { continue };
        walked += 1;
        let paints = node.paints();
        let Some(slot) = retained.tracked_slot(id) else {
            continue;
        };
        slot.chunk = UNPLACED;
        slot.is_glass = is_glass(node);
        slot.has_backdrop_segment = false;
        let span = slot.span;
        if span.room == 0 || (!paints && node.layer.is_some()) {
            continue;
        }
        let bounds = match paints {
            true => scene.bounds_of(node),
            false => rikka_types::Rect::ZERO,
        };
        if !fades.enter(scene, node, bounds, &mut run, chunks, segments) {
            continue;
        }
        if is_glass(node) && paints {
            run.flush(chunks, segments);
            segments.push(Segment::Backdrop {
                node: id,
                instance: span.first,
                region: node.rect.translate(scene.offset_of(node.group)),
            });
            if let Some(slot) = retained.tracked_slot(id) {
                slot.has_backdrop_segment = true;
            }
            continue;
        }
        let has_textured = paints && node.is_textured();
        let member = retained.placed.len() as u32;
        run.take(chunks, span, bounds, has_textured, member);
        retained.placed.push(id);
        let open = chunks.len() as u32;
        if let Some(slot) = retained.tracked_slot(id) {
            slot.chunk = open;
        }
    }
    fades.close_all(&mut run, chunks, segments);
    run.flush(chunks, segments);
    walked
}

fn prefetch_ahead(scene: &Scene, retained: &RetainedBatch, ahead: &[NodeId]) {
    if let Some(&next) = ahead.first()
        && let Some(Shape::Text(paint)) = scene.get(next).map(|node| &node.shape)
    {
        rikka_simd::prefetch(
            Arc::as_ptr(&paint.layout),
            size_of::<rikka_text::TextLayout>(),
        );
    }
    if let Some(&further) = ahead.get(1) {
        scene.prefetch(further);
        retained.prefetch(further);
    }
}
