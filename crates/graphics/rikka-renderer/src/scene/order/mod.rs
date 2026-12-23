mod flat;
mod rising;
mod strata;

use crate::scene::damage::Change;
use crate::scene::dirt::{LAYER, RANKED};
use crate::scene::node::{LayerId, Node, NodeId, Rank};
use crate::scene::scene_impl::Scene;

use flat::Flat;
use rising::Rising;
use strata::Strata;

const ABSENT: u32 = u32::MAX;

#[derive(Debug, Default)]
pub(crate) struct Sorting {
    reranked: Vec<NodeId>,
    departed: Vec<NodeId>,
    keyed: Vec<(Rank, NodeId)>,
    flat: Flat,
    strata: Strata,
    before: Vec<NodeId>,
    rising: Rising,
    moved: Vec<NodeId>,
    positions: Vec<u32>,
    positioned: bool,
}

impl Sorting {
    fn forget(&mut self) {
        self.reranked.clear();
        self.departed.clear();
        self.moved.clear();
        self.flat.forget();
        self.strata.forget();
        self.positioned = false;
    }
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
            true => {
                self.sorting.moved.clear();
                self.journal.resequenced = true;
            }
            false => {
                if shifted && self.sorting.before != self.order {
                    self.damage_reordered();
                }
                self.mark_ranked();
                self.damage_restacked();
            }
        }
        self.order_dirty = false;
        self.order_pruned = false;
        self.order_lost = false;
    }

    fn take_keyed(&mut self) {
        let Sorting {
            reranked, keyed, ..
        } = &mut self.sorting;
        keyed.clear();
        keyed.extend(reranked.iter().filter_map(|id| {
            let node = self.nodes.get(id.index, id.generation)?;
            Some((node.rank(), *id))
        }));
        keyed.sort_unstable_by_key(|(rank, _)| *rank);
        keyed.dedup_by_key(|(_, id)| *id);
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
        self.take_keyed();
        let Sorting {
            flat,
            departed,
            keyed,
            moved,
            ..
        } = &mut self.sorting;
        flat.settle(&mut self.order, departed, keyed, moved);
        false
    }

    fn prune_flat(&mut self) {
        let Sorting {
            flat,
            departed,
            moved,
            ..
        } = &mut self.sorting;
        flat.settle(&mut self.order, departed, &[], moved);
        departed.clear();
        self.sorting.positioned = false;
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
                    self.damage.add_for(node.audience, Change::anywhere(bounds));
                }
            }
        }
        self.sorting = sorting;
    }

    fn mark_ranked(&mut self) {
        let mut moved = std::mem::take(&mut self.sorting.moved);
        for id in moved.drain(..) {
            let Some(node) = self.nodes.get(id.index, id.generation) else {
                continue;
            };
            let (audience, bounds) = (node.audience, self.bounds_of(node));
            self.damage.add_for(audience, Change::anywhere(bounds));
            let node = self
                .nodes
                .get_mut(id.index, id.generation)
                .expect("moved node exists");
            if node.dirt == 0 {
                self.journal.nodes.push(id);
            }
            node.dirt |= RANKED;
        }
        self.sorting.moved = moved;
    }

    fn damage_restacked(&mut self) {
        for id in &self.journal.nodes {
            let Some(node) = self.nodes.get(id.index, id.generation) else {
                continue;
            };
            if node.dirt & LAYER != 0 {
                let change = Change::anywhere(self.bounds_of(node));
                self.damage.add_for(node.audience, change);
                self.journal.restacked_layers = true;
            }
        }
    }
}
