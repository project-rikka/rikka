mod flat;
mod rising;
mod strata;

use crate::scene::dirt::{LAYER, NEW};
use crate::scene::node::{LayerId, Node, NodeId, Rank};
use crate::scene::scene_impl::Scene;

use flat::Flat;
use rising::Rising;
use strata::Strata;

const ABSENT: u32 = u32::MAX;

const DROPPED: u8 = 1;

const KEYED: u8 = 2;

#[derive(Debug, Default)]
pub(crate) struct Sorting {
    reranked: Vec<NodeId>,
    departed: Vec<NodeId>,
    marks: Vec<u8>,
    keyed: Vec<(Rank, NodeId)>,
    flat: Flat,
    strata: Strata,
    before: Vec<NodeId>,
    rising: Rising,
    positions: Vec<u32>,
    positioned: bool,
}

impl Sorting {
    fn forget(&mut self) {
        self.reranked.clear();
        self.departed.clear();
        self.flat.forget();
        self.strata.forget();
        self.positioned = false;
    }

    fn mark(&mut self, id: NodeId, mark: u8) -> bool {
        let at = id.index as usize;
        if self.marks.len() <= at {
            self.marks.resize(at + 1, 0);
        }
        let had = self.marks[at] & mark != 0;
        self.marks[at] |= mark;
        !had
    }

    fn unmark(&mut self, id: NodeId) {
        if let Some(mark) = self.marks.get_mut(id.index as usize) {
            *mark = 0;
        }
    }
}

fn dropped(marks: &[u8], id: NodeId) -> bool {
    marks
        .get(id.index as usize)
        .is_some_and(|mark| mark & DROPPED != 0)
}

impl Scene {
    pub(crate) fn settled_order(&self) -> &[NodeId] {
        &self.order
    }

    pub(crate) fn settle_order(&mut self) {
        if self.layers_dirty {
            self.sorting.strata.deep = self.resolve_layers();
            self.layers_dirty = false;
        }
        let flat_prune = self.layers.len() == 0 && self.sorting.flat.is_valid();
        if self.order_dirty || self.order_lost || (self.order_pruned && !flat_prune) {
            self.reorder();
        } else if self.order_pruned {
            self.prune_flat();
        }
    }

    pub(super) fn rerank(&mut self, id: NodeId) {
        self.order_dirty = true;
        self.sorting.reranked.push(id);
    }

    pub(super) fn depart(&mut self, id: NodeId, node: &Node) {
        self.sorting.departed.push(id);
        if node.layer.is_some() {
            self.order_dirty = true;
        }
        self.order_pruned = true;
    }

    pub(super) fn restack_layer(&mut self, id: LayerId) {
        self.sorting.strata.restack(id);
        self.order_dirty = true;
    }

    pub(super) fn clear_order(&mut self) {
        self.reset_order();
        self.order_lost = true;
    }

    pub(super) fn reset_order(&mut self) {
        self.order.clear();
        self.order_dirty = false;
        self.order_pruned = false;
        self.order_lost = false;
        self.sorting.forget();
    }

    pub(crate) fn index_order(&mut self) {
        if self.sorting.positioned || self.sorting.flat.is_valid() {
            return;
        }
        let positions = &mut self.sorting.positions;
        if positions.len() < self.nodes.places() {
            positions.resize(self.nodes.places(), ABSENT);
        }
        for (at, id) in self.order.iter().enumerate() {
            positions[id.index as usize] = at as u32;
        }
        self.sorting.positioned = true;
    }

    pub(crate) fn order_position(&self, id: NodeId, node: &Node) -> Option<usize> {
        let at = match self.sorting.flat.is_valid() {
            true => self.sorting.flat.position(node.rank()),
            false if self.sorting.positioned => {
                *self.sorting.positions.get(id.index as usize)? as usize
            }
            false => self.order.iter().position(|other| *other == id)?,
        };
        (self.order.get(at) == Some(&id)).then_some(at)
    }

    fn reorder(&mut self) {
        let shifted = match self.layers.len() {
            0 => {
                self.sorting.strata.forget();
                self.order_flat()
            }
            _ => {
                self.sorting.flat.forget();
                self.order_layered()
            }
        };
        self.sorting.reranked.clear();
        self.sorting.departed.clear();
        self.sorting.positioned = false;
        match self.order_lost {
            true => self.journal.resequenced = true,
            false => {
                if shifted && self.sorting.before != self.order {
                    self.damage_reordered();
                }
                self.damage_restacked();
            }
        }
        self.order_dirty = false;
        self.order_pruned = false;
        self.order_lost = false;
    }

    fn take_keyed(&mut self) -> bool {
        let mut sorting = std::mem::take(&mut self.sorting);
        sorting.keyed.clear();
        let mut existing = false;
        for at in 0..sorting.departed.len() {
            sorting.mark(sorting.departed[at], DROPPED);
        }
        for at in 0..sorting.reranked.len() {
            let id = sorting.reranked[at];
            let Some(node) = self.nodes.get(id.index, id.generation) else {
                continue;
            };
            if sorting.mark(id, KEYED) {
                sorting.mark(id, DROPPED);
                existing |= node.dirt & NEW == 0;
                sorting.keyed.push((node.rank(), id));
            }
        }
        sorting.keyed.sort_unstable_by_key(|(rank, _)| *rank);
        self.sorting = sorting;
        existing
    }

    fn unmark_keyed(&mut self) {
        let sorting = &mut self.sorting;
        for at in 0..sorting.departed.len() {
            let id = sorting.departed[at];
            sorting.unmark(id);
        }
        for at in 0..sorting.keyed.len() {
            let id = sorting.keyed[at].1;
            sorting.unmark(id);
        }
    }

    fn order_flat(&mut self) -> bool {
        if !self.sorting.flat.is_valid() || self.order_lost {
            let mut before = std::mem::take(&mut self.sorting.before);
            before.clear();
            std::mem::swap(&mut self.order, &mut before);
            let ranked = self
                .nodes
                .iter()
                .map(|((index, generation), node)| (node.rank(), NodeId { index, generation }));
            self.sorting.flat.sort_whole(ranked, &mut self.order);
            self.sorting.before = before;
            return true;
        }
        let existing = self.take_keyed();
        if existing {
            self.sorting.before.clone_from(&self.order);
        }
        let drops = existing || !self.sorting.departed.is_empty();
        let Sorting {
            flat, keyed, marks, ..
        } = &mut self.sorting;
        flat.merge(&mut self.order, keyed, drops, |id| dropped(marks, id));
        self.unmark_keyed();
        existing
    }

    fn prune_flat(&mut self) {
        let mut sorting = std::mem::take(&mut self.sorting);
        for at in 0..sorting.departed.len() {
            sorting.mark(sorting.departed[at], DROPPED);
        }
        let Sorting { flat, marks, .. } = &mut sorting;
        flat.retain(&mut self.order, |id| dropped(marks, id));
        for at in 0..sorting.departed.len() {
            let id = sorting.departed[at];
            sorting.unmark(id);
        }
        sorting.departed.clear();
        sorting.positioned = false;
        self.sorting = sorting;
        self.order_pruned = false;
    }

    fn order_layered(&mut self) -> bool {
        let mut strata = std::mem::take(&mut self.sorting.strata);
        let mut next = std::mem::take(&mut self.sorting.before);
        next.clear();
        let shifted = match strata.can_follow(self) {
            true => strata.follow(self, &mut next),
            false => {
                strata.rebuild(self, &mut next);
                true
            }
        };
        std::mem::swap(&mut self.order, &mut next);
        self.sorting.before = next;
        self.sorting.strata = strata;
        shifted
    }

    fn damage_reordered(&mut self) {
        let mut sorting = std::mem::take(&mut self.sorting);
        let Sorting { rising, before, .. } = &mut sorting;
        if let Some(moved) = rising.moved(before, &self.order, self.nodes.places()) {
            self.journal.resequenced = true;
            for id in moved {
                if let Some(node) = self.nodes.get(id.index, id.generation) {
                    let bounds = self.bounds_of(node);
                    self.damage.add_for(node.audience, bounds);
                }
            }
        }
        self.sorting = sorting;
    }

    fn damage_restacked(&mut self) {
        for id in &self.journal.nodes {
            let Some(node) = self.nodes.get(id.index, id.generation) else {
                continue;
            };
            if node.dirt & LAYER != 0 {
                self.damage.add_for(node.audience, self.bounds_of(node));
                self.journal.restacked_layers = true;
            }
        }
    }
}
