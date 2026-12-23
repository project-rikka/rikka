use rikka_types::{Point, Rect, RoundedRect};
use smallvec::{SmallVec, smallvec};

use crate::scene::audience::Audience;
use crate::scene::damage::{Change, Depth};
use crate::scene::dirt::{LAYER, SHIFTED};
use crate::scene::node::{GroupClip, GroupId, LayerId, Node, NodeId};
use crate::scene::scene_impl::Scene;
use crate::scene::slab::Slab;
use crate::scene::steady;

pub(crate) const INVISIBLE: f32 = 0.5 / 255.0;

pub(super) const LAYER_DEPTH: usize = 16;

#[derive(Clone, Debug, Default)]
pub(super) struct Group {
    pub(super) parent: Option<GroupId>,
    pub(super) offset: Point,
    pub(super) clip: GroupClip,
    resolved: Point,
    resolved_clip: Option<RoundedRect>,
    children: Vec<GroupId>,
    extent: Extent,
}

#[derive(Clone, Debug, Default)]
struct Extent {
    settled: bool,
    clipped: Rect,
    escaping: Rect,
    depth: Option<Depth>,
    clipped_elsewhere: Vec<NodeId>,
}

impl Extent {
    fn include(&mut self, id: NodeId, node: &Node, group: GroupId) {
        let depth = node.depth();
        self.settled &= !node.is_restacking();
        self.depth = Some(self.depth.map_or(depth, |joined| joined.joined(depth)));
        let at_home =
            node.group == Some(group) && (node.clip.is_none() || node.clip_group == node.group);
        if !at_home {
            self.clipped_elsewhere.push(id);
            return;
        }
        let painted = node.paint_bounds(Point::ZERO, Point::ZERO);
        match node.clipped_by_group {
            true => extend_union(&mut self.clipped, painted),
            false => extend_union(&mut self.escaping, painted),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Upheaval {
    Moved,
    Reclipped,
}

type Footprint = SmallVec<[Change; 2]>;

#[derive(Debug, Default)]
pub(super) struct Members {
    ids: Vec<NodeId>,
    stale: usize,
}

impl Members {
    fn join(list: &mut Vec<Members>, slot: usize, id: NodeId) {
        if list.len() <= slot {
            list.resize_with(slot + 1, Members::default);
        }
        list[slot].ids.push(id);
    }

    fn needs_compaction(&mut self) -> bool {
        self.stale += 1;
        self.stale * 2 >= self.ids.len()
    }

    fn compact(&mut self, keeps: impl Fn(NodeId) -> bool) {
        self.ids.sort_unstable();
        self.ids.dedup();
        self.ids.retain(|id| keeps(*id));
        self.stale = 0;
    }

    fn clear(&mut self) {
        self.ids.clear();
        self.stale = 0;
    }
}

#[derive(Clone, Debug)]
pub(super) struct Layer {
    pub(super) parent: Option<LayerId>,
    pub(super) opacity: f32,
    bounds: Rect,
    chain: Vec<(LayerId, f32)>,
    children: Vec<LayerId>,
}

impl Layer {
    fn new() -> Self {
        Self {
            parent: None,
            opacity: 1.0,
            bounds: Rect::ZERO,
            chain: Vec::new(),
            children: Vec::new(),
        }
    }
}

pub(super) fn fades(opacity: f32) -> bool {
    opacity > INVISIBLE && opacity < 1.0
}

impl Scene {
    pub fn create_group(&mut self) -> GroupId {
        let (index, generation) = self.groups.insert(Group::default());
        let id = GroupId { index, generation };
        self.journal.groups.push(id);
        self.mark_group_changed(index);
        id
    }

    pub fn set_group(&mut self, id: GroupId, parent: Option<GroupId>, offset: Point) -> bool {
        let parent = parent.filter(|above| !self.within_group(*above, id));
        let Some(group) = self.groups.get(id.index, id.generation) else {
            return false;
        };
        let was_within = group.parent;
        if (was_within, group.offset) == (parent, offset) {
            return false;
        }
        let before = self.footprint(id, Upheaval::Moved);
        let group = self
            .groups
            .get_mut(id.index, id.generation)
            .expect("entry exists");
        group.parent = parent;
        group.offset = offset;
        self.journal.groups.push(id);
        if was_within != parent {
            self.reparent(id, was_within, parent);
        }
        self.resolve_from(id);
        let after = self.footprint(id, Upheaval::Moved);
        for change in before.into_iter().chain(after) {
            self.damage.add(change);
        }
        true
    }

    fn footprint(&mut self, root: GroupId, upheaval: Upheaval) -> Footprint {
        if self.damage.is_replaying() {
            return Footprint::new();
        }
        let mut footprint: Footprint = smallvec![Change::anywhere(Rect::ZERO)];
        let mut pending: SmallVec<[(GroupId, usize); 8]> = smallvec![(root, 0)];
        while let Some((id, mut part)) = pending.pop() {
            self.settle_extent(id);
            let Some(group) = self.groups.get(id.index, id.generation) else {
                continue;
            };
            if id != root && matches!(group.clip, GroupClip::Only(_)) {
                if upheaval == Upheaval::Reclipped {
                    continue;
                }
                part = footprint.len();
                footprint.push(Change::anywhere(Rect::ZERO));
            }
            pending.extend(group.children.iter().map(|child| (*child, part)));
            let Some(depth) = group.extent.depth else {
                continue;
            };
            let clipped = group.extent.clipped.translate(group.resolved);
            let clipped = match group.resolved_clip {
                Some(clip) => clipped.intersection(&clip.rect).unwrap_or(Rect::ZERO),
                None => clipped,
            };
            let escaping = match upheaval {
                Upheaval::Moved => group.extent.escaping.translate(group.resolved),
                Upheaval::Reclipped => Rect::ZERO,
            };
            let elsewhere = group
                .extent
                .clipped_elsewhere
                .iter()
                .filter_map(|id| self.get(*id))
                .map(|node| self.bounds_of(node));
            footprint[part] = [clipped, escaping]
                .into_iter()
                .chain(elsewhere)
                .fold(footprint[part], |joined, rect| {
                    joined.joined(Change::new(rect, depth))
                });
        }
        footprint
    }

    fn settle_extent(&mut self, id: GroupId) {
        let Some(group) = self.groups.get_mut(id.index, id.generation) else {
            return;
        };
        if group.extent.settled {
            return;
        }
        let mut elsewhere = std::mem::take(&mut group.extent.clipped_elsewhere);
        elsewhere.clear();
        let mut extent = Extent {
            settled: true,
            clipped_elsewhere: elsewhere,
            ..Extent::default()
        };
        let members = self.grouped.get(id.index as usize);
        for &member in members.into_iter().flat_map(|members| &members.ids) {
            if let Some(node) = self.nodes.get(member.index, member.generation)
                && node.paints()
                && (node.group == Some(id) || node.clip_group == Some(id))
            {
                extent.include(member, node, id);
            }
        }
        if let Some(group) = self.groups.get_mut(id.index, id.generation) {
            group.extent = extent;
        }
    }

    pub(super) fn unsettle_extents(&mut self, group: Option<GroupId>, clip_group: Option<GroupId>) {
        for id in [group, clip_group].into_iter().flatten() {
            if let Some(group) = self.groups.get_mut(id.index, id.generation) {
                group.extent.settled = false;
            }
        }
    }

    pub fn set_group_clip(&mut self, id: GroupId, clip: GroupClip) -> bool {
        let Some(group) = self.groups.get_mut(id.index, id.generation) else {
            return false;
        };
        if group.clip == clip {
            return false;
        }
        let was = group.resolved_clip;
        let before = self.footprint(id, Upheaval::Reclipped);
        self.journal.groups.push(id);
        if let Some(group) = self.groups.get_mut(id.index, id.generation) {
            group.clip = clip;
        }
        self.resolve_from(id);
        let now = self.group_clip_at(id.index as usize + 1);
        if was == now {
            return true;
        }
        let after = self.footprint(id, Upheaval::Reclipped);
        let kept = steady::under_clips(was, now);
        for change in before.into_iter().chain(after) {
            self.damage.add_outside(Audience::Everyone, change, &kept);
        }
        true
    }

    pub(super) fn put_group(&mut self, id: GroupId) {
        if self.groups.get(id.index, id.generation).is_none() {
            self.groups.put(id.index, id.generation, Group::default());
            self.mark_group_changed(id.index);
            self.resolve_from(id);
        }
    }

    fn mark_group_changed(&mut self, index: u32) {
        self.journal.moved_groups.push(index + 1);
        self.journal.reclipped_groups.push(index + 1);
    }

    fn reparent(&mut self, id: GroupId, from: Option<GroupId>, to: Option<GroupId>) {
        if let Some(from) = from
            && let Some(parent) = self.groups.get_mut(from.index, from.generation)
        {
            parent.children.retain(|child| *child != id);
        }
        if let Some(to) = to
            && let Some(parent) = self.groups.get_mut(to.index, to.generation)
        {
            parent.children.push(id);
        }
    }

    pub fn remove_group(&mut self, id: GroupId) {
        let before = self.footprint(id, Upheaval::Moved);
        let Some(group) = self.groups.remove(id.index, id.generation) else {
            return;
        };
        self.journal.gone_groups.push(id);
        for change in before {
            self.damage.add(change);
        }
        self.mark_group_changed(id.index);
        self.reparent(id, group.parent, None);
        self.shift_members(id);
        for child in group.children {
            self.resolve_from(child);
            for change in self.footprint(child, Upheaval::Moved) {
                self.damage.add(change);
            }
        }
    }

    pub fn create_layer(&mut self) -> LayerId {
        let (index, generation) = self.layers.insert(Layer::new());
        let id = LayerId { index, generation };
        self.journal.layers.push(id);
        self.layers_dirty = true;
        id
    }

    pub fn set_layer(&mut self, id: LayerId, parent: Option<LayerId>, opacity: f32) -> bool {
        let parent = parent.filter(|above| self.is_nested_in(*above, id));
        self.assign_layer(id, parent, opacity)
    }

    pub(super) fn assign_layer(
        &mut self,
        id: LayerId,
        parent: Option<LayerId>,
        opacity: f32,
    ) -> bool {
        let opacity = opacity.clamp(0.0, 1.0);
        let Some(layer) = self.layers.get_mut(id.index, id.generation) else {
            return false;
        };
        if (layer.parent, layer.opacity) == (parent, opacity) {
            return false;
        }
        let (was, was_within, covered) = (layer.opacity, layer.parent, layer.bounds);
        layer.parent = parent;
        layer.opacity = opacity;
        self.faded = self.faded - usize::from(fades(was)) + usize::from(fades(opacity));
        if !self.damage.is_replaying() {
            let shown = match covered.is_empty() {
                true => self.layer_member_bounds(id),
                false => covered,
            };
            self.damage.add(Change::anywhere(shown));
        }
        self.journal.layers.push(id);
        let shows = |opacity: f32| (fades(opacity), opacity <= INVISIBLE);
        if was_within != parent {
            self.relink_layer(id, was_within, parent);
            self.restack_layer(id);
            self.mark_restacked(id);
        } else if shows(was) != shows(opacity) {
            self.mark_restacked(id);
        } else {
            self.journal.faded_layers = true;
        }
        self.layers_dirty = true;
        true
    }

    pub(super) fn put_layer(&mut self, id: LayerId) {
        if self.layers.get(id.index, id.generation).is_some() {
            return;
        }
        if let Some((index, generation)) = self.layers.id_at(id.index as usize) {
            self.remove_layer(LayerId { index, generation });
        }
        self.layers.put(id.index, id.generation, Layer::new());
        self.layers_dirty = true;
    }

    fn relink_layer(&mut self, id: LayerId, from: Option<LayerId>, to: Option<LayerId>) {
        if let Some(from) = from
            && let Some(parent) = self.layers.get_mut(from.index, from.generation)
        {
            parent.children.retain(|child| *child != id);
        }
        if let Some(to) = to
            && let Some(parent) = self.layers.get_mut(to.index, to.generation)
        {
            parent.children.push(id);
        }
    }

    fn is_nested_in(&self, above: LayerId, id: LayerId) -> bool {
        let mut current = Some(above);
        for _ in 0..LAYER_DEPTH {
            let Some(at) = current else { return true };
            if at == id {
                return false;
            }
            let Some(layer) = self.layers.get(at.index, at.generation) else {
                return false;
            };
            current = layer.parent;
        }
        false
    }

    pub fn remove_layer(&mut self, id: LayerId) {
        if self.layers.get(id.index, id.generation).is_none() {
            return;
        }
        self.mark_restacked(id);
        let layer = self
            .layers
            .remove(id.index, id.generation)
            .expect("layer exists");
        self.journal.gone_layers.push(id);
        self.faded -= usize::from(fades(layer.opacity));
        self.damage.add(Change::anywhere(layer.bounds));
        self.restack_layer(id);
        self.layers_dirty = true;
        self.relink_layer(id, layer.parent, None);
        if let Some(members) = self.layered.get_mut(id.index as usize) {
            members.clear();
        }
    }

    pub(super) fn resolve_layers(&mut self) -> bool {
        let mut deep = false;
        for index in 0..self.layers.places() {
            let Some((at, generation)) = self.layers.id_at(index) else {
                continue;
            };
            let mut chain =
                std::mem::take(&mut self.layers.at_mut(index).expect("slot is occupied").chain);
            chain.clear();
            let mut current = Some(LayerId {
                index: at,
                generation,
            });
            for _ in 0..LAYER_DEPTH {
                let Some(id) = current else { break };
                let Some(layer) = self.layers.get(id.index, id.generation) else {
                    break;
                };
                chain.push((id, layer.opacity));
                current = layer.parent;
            }
            chain.reverse();
            deep |= chain.len() >= LAYER_DEPTH;
            self.layers.at_mut(index).expect("slot is occupied").chain = chain;
        }
        deep
    }

    fn layer_member_bounds(&self, target: LayerId) -> Rect {
        let mut bounds = Rect::ZERO;
        self.visit_layer_members(target, |_, node| {
            if node.paints() {
                extend_union(&mut bounds, self.bounds_of(node));
            }
        });
        bounds
    }

    fn mark_restacked(&mut self, target: LayerId) {
        self.journal.restacked_layers = true;
        let mut members = std::mem::take(&mut self.restacking);
        self.visit_layer_members(target, |id, _| members.push(id));
        for &id in &members {
            self.mark(id, LAYER);
        }
        members.clear();
        self.restacking = members;
    }

    fn visit_layer_members(&self, target: LayerId, mut visit: impl FnMut(NodeId, &Node)) {
        let mut pending: SmallVec<[(LayerId, usize); 8]> = SmallVec::new();
        pending.push((target, 1));
        while let Some((layer, depth)) = pending.pop() {
            let Some(entry) = self.layers.get(layer.index, layer.generation) else {
                continue;
            };
            if depth < LAYER_DEPTH {
                pending.extend(entry.children.iter().map(|child| (*child, depth + 1)));
            }
            let members = self.layered.get(layer.index as usize);
            for member in members.into_iter().flat_map(|members| &members.ids) {
                if let Some(node) = self
                    .nodes
                    .get(member.index, member.generation)
                    .filter(|node| node.layer == Some(layer))
                {
                    visit(*member, node);
                }
            }
        }
    }

    pub(super) fn join_layer(&mut self, id: NodeId, layer: Option<LayerId>) {
        if let Some(layer) = layer {
            Members::join(&mut self.layered, layer.index as usize, id);
        }
    }

    pub(super) fn leave_layer(&mut self, layer: Option<LayerId>) {
        let Some(layer) = layer else { return };
        let slot = layer.index as usize;
        let Some(members) = self.layered.get_mut(slot) else {
            return;
        };
        if !members.needs_compaction() {
            return;
        }
        let mut members = std::mem::take(members);
        let holder = self
            .layers
            .id_at(slot)
            .map(|(index, generation)| LayerId { index, generation });
        members.compact(|id| {
            self.nodes
                .get(id.index, id.generation)
                .is_some_and(|node| node.layer.is_some() && node.layer == holder)
        });
        self.layered[slot] = members;
    }

    pub(super) fn move_layer(&mut self, id: NodeId, from: Option<LayerId>, to: Option<LayerId>) {
        if from != to {
            self.leave_layer(from);
            self.join_layer(id, to);
        }
    }

    pub(crate) fn layer_chain(&self, layer: Option<LayerId>) -> &[(LayerId, f32)] {
        layer
            .and_then(|id| self.layers.get(id.index, id.generation))
            .map_or(&[], |layer| layer.chain.as_slice())
    }

    pub(crate) fn layer_opacity(&self, id: LayerId) -> Option<f32> {
        self.layers
            .get(id.index, id.generation)
            .map(|layer| layer.opacity)
    }

    pub(crate) fn set_layer_bounds(&mut self, id: LayerId, bounds: Rect) {
        if let Some(layer) = self.layers.get_mut(id.index, id.generation) {
            layer.bounds = bounds;
        }
    }

    pub(crate) fn widen_layer_bounds(&mut self, id: LayerId, bounds: Rect) {
        if let Some(layer) = self.layers.get_mut(id.index, id.generation) {
            extend_union(&mut layer.bounds, bounds);
        }
    }

    pub(crate) fn layer_bounds(&self, id: LayerId) -> Option<Rect> {
        self.layers
            .get(id.index, id.generation)
            .map(|layer| layer.bounds)
    }

    pub(crate) fn has_fades(&self) -> bool {
        self.faded != 0
    }

    pub(crate) fn offset_of(&self, group: Option<GroupId>) -> Point {
        offset_of(&self.groups, group)
    }

    pub(crate) fn bounds_of(&self, node: &Node) -> Rect {
        bounds_of(&self.groups, node)
    }

    pub(crate) fn group_clip_of(&self, node: &Node) -> Option<RoundedRect> {
        group_clip_of(&self.groups, node)
    }

    pub(crate) fn group_slot(group: Option<GroupId>) -> u32 {
        group.map_or(0, |id| id.index + 1)
    }

    pub(crate) fn group_slots(&self) -> usize {
        self.groups.places() + 1
    }

    pub(crate) fn group_offset_at(&self, slot: usize) -> [f32; 2] {
        let offset = slot
            .checked_sub(1)
            .and_then(|index| self.groups.at(index))
            .map_or(Point::ZERO, |group| group.resolved);
        [offset.x, offset.y]
    }

    pub(crate) fn group_clip_at(&self, slot: usize) -> Option<RoundedRect> {
        slot.checked_sub(1)
            .and_then(|index| self.groups.at(index))
            .and_then(|group| group.resolved_clip)
    }

    fn resolve_from(&mut self, id: GroupId) {
        let mut pending = std::mem::take(&mut self.resolving);
        pending.clear();
        pending.push(id);
        while let Some(id) = pending.pop() {
            let Some(group) = self.groups.get(id.index, id.generation) else {
                continue;
            };
            let (above, bounded) = group
                .parent
                .and_then(|parent| self.groups.get(parent.index, parent.generation))
                .map_or((Point::ZERO, None), |parent| {
                    (parent.resolved, parent.resolved_clip)
                });
            let resolved = above + group.offset;
            let resolved_clip = resolve_clip(group.clip, above, bounded);
            let group = self
                .groups
                .get_mut(id.index, id.generation)
                .expect("entry exists");
            if group.resolved == resolved && group.resolved_clip == resolved_clip {
                continue;
            }
            let was_clip = std::mem::replace(&mut group.resolved_clip, resolved_clip);
            let moved = std::mem::replace(&mut group.resolved, resolved) != resolved;
            pending.extend(group.children.iter().copied());
            if was_clip != resolved_clip {
                self.journal.reclipped_groups.push(id.index + 1);
            }
            if moved {
                self.journal.moved_groups.push(id.index + 1);
            }
            self.shift_members(id);
        }
        self.resolving = pending;
    }

    fn within_group(&self, inner: GroupId, outer: GroupId) -> bool {
        let mut current = Some(inner);
        while let Some(at) = current {
            if at == outer {
                return true;
            }
            current = self
                .groups
                .get(at.index, at.generation)
                .and_then(|group| group.parent);
        }
        false
    }

    pub(super) fn add_member(&mut self, id: NodeId, group: Option<GroupId>) {
        if let Some(group) = group {
            Members::join(&mut self.grouped, group.index as usize, id);
        }
    }

    pub(super) fn remove_from_groups(&mut self, node: &Node) {
        self.remove_member(node.group);
        if node.clip_group != node.group {
            self.remove_member(node.clip_group);
        }
    }

    pub(super) fn move_clip(
        &mut self,
        id: NodeId,
        group: Option<GroupId>,
        from: Option<GroupId>,
        to: Option<GroupId>,
    ) {
        self.unsettle_extents(from, to);
        if from != group {
            self.remove_member(from);
        }
        if to != group {
            self.add_member(id, to);
        }
    }

    fn remove_member(&mut self, group: Option<GroupId>) {
        let Some(slot) = group.map(|group| group.index as usize) else {
            return;
        };
        let Some(members) = self.grouped.get_mut(slot) else {
            return;
        };
        if !members.needs_compaction() {
            return;
        }
        let mut members = std::mem::take(members);
        let holder = self
            .groups
            .id_at(slot)
            .map(|(index, generation)| GroupId { index, generation });
        members.compact(|id| holder.is_some_and(|holder| self.belongs(id, holder)));
        self.grouped[slot] = members;
    }

    fn belongs(&self, id: NodeId, group: GroupId) -> bool {
        self.nodes
            .get(id.index, id.generation)
            .is_some_and(|node| node.group == Some(group) || node.clip_group == Some(group))
    }

    fn shift_members(&mut self, group: GroupId) {
        let slot = group.index as usize;
        let Some(mut members) = self.grouped.get_mut(slot).map(std::mem::take) else {
            return;
        };
        let before = members.ids.len();
        members.ids.retain(|id| {
            let belongs = self.belongs(*id, group);
            if belongs {
                self.mark(*id, SHIFTED);
            }
            belongs
        });
        members.stale = members.stale.saturating_sub(before - members.ids.len());
        if self.groups.get(group.index, group.generation).is_none() {
            members.ids.clear();
            members.stale = 0;
        }
        self.grouped[slot] = members;
    }
}

pub(super) fn offset_of(groups: &Slab<Group>, group: Option<GroupId>) -> Point {
    let Some(id) = group else {
        return Point::ZERO;
    };
    groups
        .get(id.index, id.generation)
        .map_or(Point::ZERO, |group| group.resolved)
}

pub(super) fn group_clip_of(groups: &Slab<Group>, node: &Node) -> Option<RoundedRect> {
    let id = node.group.filter(|_| node.clipped_by_group)?;
    groups
        .get(id.index, id.generation)
        .and_then(|group| group.resolved_clip)
}

pub(super) fn bounds_of(groups: &Slab<Group>, node: &Node) -> Rect {
    let bounds = node.paint_bounds(
        offset_of(groups, node.group),
        offset_of(groups, node.clip_group),
    );
    match group_clip_of(groups, node) {
        Some(clip) => bounds.intersection(&clip.rect).unwrap_or(Rect::ZERO),
        None => bounds,
    }
}

fn extend_union(bounds: &mut Rect, painted: Rect) {
    if painted.is_empty() {
        return;
    }
    *bounds = match bounds.is_empty() {
        true => painted,
        false => bounds.union(&painted),
    };
}

fn resolve_clip(
    clip: GroupClip,
    above: Point,
    bounded: Option<RoundedRect>,
) -> Option<RoundedRect> {
    let placed = |shape: RoundedRect| RoundedRect::new(shape.rect.translate(above), shape.radii);
    match clip {
        GroupClip::Inherit => bounded,
        GroupClip::Narrow(shape) => {
            let shape = placed(shape);
            Some(match bounded {
                Some(outer) => shape
                    .intersect(outer)
                    .unwrap_or(RoundedRect::rect(Rect::ZERO)),
                None => shape,
            })
        }
        GroupClip::Only(shape) => shape.map(placed),
    }
}
