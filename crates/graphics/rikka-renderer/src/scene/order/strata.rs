use smallvec::SmallVec;

use crate::scene::dirt::NEW;
use crate::scene::node::{LayerId, NodeId, Rank};
use crate::scene::scene_impl::Scene;
use crate::scene::tree::LAYER_DEPTH;

type Plane = (i32, u64);

type Entry = (Rank, Member);

type Edit = (u32, Entry);

const UNPLACED: u32 = u32::MAX;

const ROOT: u32 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Member {
    Node(NodeId),
    Layer(LayerId),
}

#[derive(Clone, Copy, Debug)]
struct Placed {
    generation: u32,
    bucket: u32,
    rank: Rank,
}

impl Default for Placed {
    fn default() -> Self {
        Self {
            generation: 0,
            bucket: UNPLACED,
            rank: (0, 0, 0, 0),
        }
    }
}

#[derive(Clone, Debug)]
struct Placement {
    id: Option<LayerId>,
    bucket: u32,
    ranks: SmallVec<[Rank; 2]>,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            id: None,
            bucket: UNPLACED,
            ranks: SmallVec::new(),
        }
    }
}

#[derive(Debug, Default)]
struct Edits {
    removals: Vec<Edit>,
    insertions: Vec<Edit>,
    root_removals: Vec<Entry>,
    root_insertions: Vec<Entry>,
    merged: Vec<Entry>,
    touched: Vec<u32>,
}

impl Edits {
    fn remove(&mut self, bucket: u32, entry: Entry) {
        self.removals.push((bucket, entry));
    }

    fn insert(&mut self, bucket: u32, entry: Entry) {
        self.insertions.push((bucket, entry));
    }

    fn settle(&mut self, buckets: &mut [Vec<Entry>]) {
        let key = |(bucket, (rank, _)): &Edit| (*bucket, *rank);
        self.removals.sort_unstable_by_key(key);
        self.insertions.sort_unstable_by_key(key);
        let Edits {
            removals,
            insertions,
            root_removals,
            root_insertions,
            merged,
            touched,
        } = self;
        let (mut gone, mut fresh) = (removals.as_slice(), insertions.as_slice());
        while let Some(bucket) = [gone.first(), fresh.first()]
            .into_iter()
            .flatten()
            .map(|(bucket, _)| *bucket)
            .min()
        {
            let leaving = gone.partition_point(|(at, _)| *at == bucket);
            let arriving = fresh.partition_point(|(at, _)| *at == bucket);
            let (leave, rest) = gone.split_at(leaving);
            let (arrive, others) = fresh.split_at(arriving);
            gone = rest;
            fresh = others;
            let leave = leave.iter().map(|(_, entry)| *entry);
            let arrive = arrive.iter().map(|(_, entry)| *entry);
            match bucket {
                ROOT => {
                    root_removals.extend(leave);
                    root_insertions.extend(arrive);
                }
                _ => {
                    let held = &mut buckets[bucket as usize];
                    let leave: SmallVec<[Entry; 8]> = leave.collect();
                    let arrive: SmallVec<[Entry; 8]> = arrive.collect();
                    splice(held, &leave, &arrive, merged);
                    touched.push(bucket - 1);
                }
            }
        }
        removals.clear();
        insertions.clear();
    }

    fn settle_root(&mut self, root: &mut Vec<Entry>) {
        self.root_removals.sort_unstable_by_key(|(rank, _)| *rank);
        self.root_insertions.sort_unstable_by_key(|(rank, _)| *rank);
        splice(
            root,
            &self.root_removals,
            &self.root_insertions,
            &mut self.merged,
        );
        self.root_removals.clear();
        self.root_insertions.clear();
    }
}

#[derive(Debug, Default)]
pub(super) struct Strata {
    live: bool,
    pub(super) deep: bool,
    buckets: Vec<Vec<Entry>>,
    nodes: Vec<Placed>,
    layers: Vec<Placement>,
    restacked: Vec<LayerId>,
    planes: Vec<(LayerId, Rank)>,
    edits: Edits,
    requeued: Vec<NodeId>,
    picked: Vec<bool>,
    levels: Vec<Vec<u32>>,
    queued: Vec<bool>,
}

impl Strata {
    pub(super) fn forget(&mut self) {
        self.live = false;
        self.restacked.clear();
    }

    pub(super) fn restack(&mut self, id: LayerId) {
        if self.live {
            self.restacked.push(id);
        }
    }

    pub(super) fn can_follow(&self, scene: &Scene) -> bool {
        let changes =
            scene.sorting.reranked.len() + scene.sorting.departed.len() + self.restacked.len();
        self.live && !self.deep && !scene.order_lost && changes * 2 < scene.nodes.len()
    }

    pub(super) fn rebuild(&mut self, scene: &Scene, next: &mut Vec<NodeId>) {
        let places = scene.layers.places();
        for bucket in &mut self.buckets {
            bucket.clear();
        }
        self.buckets.resize_with(places + 1, Vec::new);
        let planes = &mut self.planes;
        planes.clear();
        for ((index, generation), node) in scene.nodes.iter() {
            let rank = node.rank();
            let bucket = bucket_of(scene, node.layer);
            let id = NodeId { index, generation };
            self.buckets[bucket as usize].push((rank, Member::Node(id)));
            if let Some(layer) = node.layer.filter(|_| bucket != ROOT) {
                planes.push((layer, rank));
            }
        }
        lowest_per_plane(planes);
        for at in 0..planes.len() {
            let (layer, rank) = planes[at];
            let chain = scene.layer_chain(Some(layer));
            let above = &chain[..chain.len().saturating_sub(1)];
            planes.extend(above.iter().map(|(outer, _)| (*outer, rank)));
        }
        lowest_per_plane(planes);
        for (layer, rank) in planes.iter() {
            let parent = scene
                .layers
                .get(layer.index, layer.generation)
                .and_then(|layer| layer.parent);
            self.buckets[bucket_of(scene, parent) as usize].push((*rank, Member::Layer(*layer)));
        }
        for bucket in &mut self.buckets {
            bucket.sort_unstable_by_key(|(rank, _)| *rank);
        }
        flatten(&self.buckets, 0, None, 0, next);
        self.record(scene);
    }

    fn record(&mut self, scene: &Scene) {
        self.nodes.clear();
        self.nodes.resize(scene.nodes.places(), Placed::default());
        self.layers.clear();
        self.layers
            .resize(scene.layers.places(), Placement::default());
        for (bucket, entries) in self.buckets.iter().enumerate() {
            for (rank, member) in entries {
                match *member {
                    Member::Node(id) => {
                        self.nodes[id.index as usize] = Placed {
                            generation: id.generation,
                            bucket: bucket as u32,
                            rank: *rank,
                        };
                    }
                    Member::Layer(id) => {
                        let placement = &mut self.layers[id.index as usize];
                        placement.id = Some(id);
                        placement.bucket = bucket as u32;
                        placement.ranks.push(*rank);
                    }
                }
            }
        }
        self.restacked.clear();
        self.live = true;
    }

    pub(super) fn follow(&mut self, scene: &Scene, next: &mut Vec<NodeId>) -> bool {
        let places = scene.layers.places();
        self.buckets.resize_with(places + 1, Vec::new);
        self.layers.resize(places, Placement::default());
        self.queued.resize(places, false);
        self.levels.resize_with(LAYER_DEPTH + 1, Vec::new);
        if self.nodes.len() < scene.nodes.places() {
            self.nodes.resize(scene.nodes.places(), Placed::default());
        }
        let mut shifted = self.unstack(scene);
        self.unplace_departed(scene);
        shifted |= self.place_reranked(scene);
        self.settle_edits(scene);
        for depth in (1..=LAYER_DEPTH).rev() {
            let level = std::mem::take(&mut self.levels[depth]);
            for &slot in &level {
                self.queued[slot as usize] = false;
                shifted |= self.replan(scene, slot);
            }
            self.levels[depth] = level;
            self.levels[depth].clear();
            self.settle_edits(scene);
        }
        self.edits.settle_root(&mut self.buckets[ROOT as usize]);
        flatten(&self.buckets, 0, None, 0, next);
        shifted
    }

    fn unstack(&mut self, scene: &Scene) -> bool {
        let mut shifted = false;
        let mut restacked = std::mem::take(&mut self.restacked);
        for &id in &restacked {
            let slot = id.index as usize;
            let live = scene.layers.get(id.index, id.generation).is_some();
            if self.layers[slot].id == Some(id) {
                let placement = &mut self.layers[slot];
                let ranks = std::mem::take(&mut placement.ranks);
                if placement.bucket != UNPLACED {
                    for rank in ranks {
                        self.edits
                            .remove(placement.bucket, (rank, Member::Layer(id)));
                    }
                    shifted = true;
                }
                placement.bucket = UNPLACED;
                if !live {
                    placement.id = None;
                    shifted |= self.empty_bucket(scene, slot);
                }
            }
            if live {
                self.affect(scene, id);
            }
        }
        restacked.clear();
        self.restacked = restacked;
        shifted
    }

    fn empty_bucket(&mut self, scene: &Scene, slot: usize) -> bool {
        let mut held = std::mem::take(&mut self.buckets[slot + 1]);
        let emptied = !held.is_empty();
        for (_, member) in held.drain(..) {
            match member {
                Member::Node(id) => {
                    let placed = &mut self.nodes[id.index as usize];
                    if placed.generation == id.generation {
                        placed.bucket = UNPLACED;
                    }
                    self.requeued.push(id);
                }
                Member::Layer(child) => {
                    let placement = &mut self.layers[child.index as usize];
                    if placement.id == Some(child) {
                        placement.bucket = UNPLACED;
                        placement.ranks.clear();
                    }
                    if scene.layers.get(child.index, child.generation).is_some() {
                        self.affect(scene, child);
                    }
                }
            }
        }
        self.buckets[slot + 1] = held;
        emptied
    }

    fn unplace_departed(&mut self, scene: &Scene) {
        for id in &scene.sorting.departed {
            let placed = &mut self.nodes[id.index as usize];
            if placed.generation == id.generation && placed.bucket != UNPLACED {
                self.edits
                    .remove(placed.bucket, (placed.rank, Member::Node(*id)));
                placed.bucket = UNPLACED;
            }
        }
    }

    fn place_reranked(&mut self, scene: &Scene) -> bool {
        let mut shifted = false;
        let mut requeued = std::mem::take(&mut self.requeued);
        if self.picked.len() < scene.nodes.places() {
            self.picked.resize(scene.nodes.places(), false);
        }
        for &id in scene.sorting.reranked.iter().chain(&requeued) {
            let Some(node) = scene.nodes.get(id.index, id.generation) else {
                continue;
            };
            let at = id.index as usize;
            if std::mem::replace(&mut self.picked[at], true) {
                continue;
            }
            let placed = self.nodes[at];
            if placed.generation == id.generation && placed.bucket != UNPLACED {
                self.edits
                    .remove(placed.bucket, (placed.rank, Member::Node(id)));
                shifted |= node.dirt & NEW == 0;
            }
            let bucket = bucket_of(scene, node.layer);
            let rank = node.rank();
            self.edits.insert(bucket, (rank, Member::Node(id)));
            self.nodes[at] = Placed {
                generation: id.generation,
                bucket,
                rank,
            };
        }
        for &id in scene.sorting.reranked.iter().chain(&requeued) {
            if let Some(picked) = self.picked.get_mut(id.index as usize) {
                *picked = false;
            }
        }
        requeued.clear();
        self.requeued = requeued;
        shifted
    }

    fn settle_edits(&mut self, scene: &Scene) {
        self.edits.settle(&mut self.buckets);
        let mut touched = std::mem::take(&mut self.edits.touched);
        for &slot in &touched {
            if let Some((index, generation)) = scene.layers.id_at(slot as usize) {
                self.affect(scene, LayerId { index, generation });
            }
        }
        touched.clear();
        self.edits.touched = touched;
    }

    fn affect(&mut self, scene: &Scene, id: LayerId) {
        let slot = id.index as usize;
        let depth = scene.layer_chain(Some(id)).len();
        if depth == 0 || std::mem::replace(&mut self.queued[slot], true) {
            return;
        }
        self.levels[depth].push(id.index);
    }

    fn replan(&mut self, scene: &Scene, slot: u32) -> bool {
        let Some((index, generation)) = scene.layers.id_at(slot as usize) else {
            return false;
        };
        let id = LayerId { index, generation };
        let parent = scene
            .layers
            .get(index, generation)
            .and_then(|layer| layer.parent);
        let target = bucket_of(scene, parent);
        let fresh = lowest_ranks(&self.buckets[slot as usize + 1]);
        let target = match fresh.is_empty() {
            true => UNPLACED,
            false => target,
        };
        let placement = &mut self.layers[slot as usize];
        if placement.id != Some(id) {
            *placement = Placement {
                id: Some(id),
                ..Placement::default()
            };
        }
        if placement.bucket == target && placement.ranks == fresh {
            return false;
        }
        let stays = placement.bucket == target;
        let mut shifted = false;
        if placement.bucket != UNPLACED {
            for rank in &placement.ranks {
                if !(stays && fresh.contains(rank)) {
                    self.edits
                        .remove(placement.bucket, (*rank, Member::Layer(id)));
                    shifted = true;
                }
            }
        }
        if target != UNPLACED {
            for rank in &fresh {
                if !(stays && placement.ranks.contains(rank)) {
                    self.edits.insert(target, (*rank, Member::Layer(id)));
                }
            }
        }
        placement.bucket = target;
        placement.ranks = fresh;
        shifted
    }
}

fn bucket_of(scene: &Scene, layer: Option<LayerId>) -> u32 {
    layer
        .filter(|id| scene.layers.get(id.index, id.generation).is_some())
        .map_or(ROOT, |id| id.index + 1)
}

fn plane_of(rank: Rank) -> Plane {
    (rank.0, rank.1)
}

fn lowest_ranks(entries: &[Entry]) -> SmallVec<[Rank; 2]> {
    let mut lowest = SmallVec::new();
    let mut rest = entries;
    while let Some((rank, _)) = rest.first() {
        lowest.push(*rank);
        let plane = plane_of(*rank);
        rest = &rest[rest.partition_point(|(other, _)| plane_of(*other) == plane)..];
    }
    lowest
}

fn lowest_per_plane(planes: &mut Vec<(LayerId, Rank)>) {
    planes.sort_unstable_by_key(|(layer, rank)| (*layer, *rank));
    planes.dedup_by(|later, first| later.0 == first.0 && plane_of(later.1) == plane_of(first.1));
}

fn splice(bucket: &mut Vec<Entry>, leave: &[Entry], arrive: &[Entry], merged: &mut Vec<Entry>) {
    let first = |entries: &[Entry]| {
        entries.first().map_or(bucket.len(), |(rank, _)| {
            bucket.partition_point(|(other, _)| other < rank)
        })
    };
    let start = first(leave).min(first(arrive));
    merged.clear();
    let mut leave = leave.iter().peekable();
    let mut arrive = arrive.iter().peekable();
    for entry in &bucket[start..] {
        while leave.next_if(|(rank, _)| *rank < entry.0).is_some() {}
        if leave.next_if(|gone| *gone == entry).is_some() {
            continue;
        }
        while let Some(fresh) = arrive.next_if(|(rank, _)| *rank < entry.0) {
            merged.push(*fresh);
        }
        merged.push(*entry);
    }
    merged.extend(arrive);
    bucket.truncate(start);
    bucket.extend_from_slice(merged);
}

fn flatten(
    buckets: &[Vec<Entry>],
    bucket: usize,
    plane: Option<Plane>,
    depth: usize,
    out: &mut Vec<NodeId>,
) {
    if depth > LAYER_DEPTH {
        return;
    }
    let entries = buckets[bucket].as_slice();
    let entries = match plane {
        Some(plane) => {
            let start = entries.partition_point(|(rank, _)| plane_of(*rank) < plane);
            let rest = &entries[start..];
            &rest[..rest.partition_point(|(rank, _)| plane_of(*rank) == plane)]
        }
        None => entries,
    };
    for (rank, member) in entries {
        match member {
            Member::Node(id) => out.push(*id),
            Member::Layer(id) => flatten(
                buckets,
                id.index as usize + 1,
                Some(plane_of(*rank)),
                depth + 1,
                out,
            ),
        }
    }
}
