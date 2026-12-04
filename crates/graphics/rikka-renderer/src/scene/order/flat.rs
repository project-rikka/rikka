use crate::scene::node::{NodeId, Rank};

use super::rising::Rising;

#[derive(Debug, Default)]
pub(super) struct Flat {
    valid: bool,
    ranks: Vec<Rank>,
    settled: Vec<Rank>,
    indexed: bool,
    keyed: Vec<(Rank, NodeId)>,
    gone: Vec<(u32, NodeId)>,
    leaving: Vec<u8>,
    gaps: Vec<u32>,
    settles: u64,
    left: Vec<Left>,
    rekeyed: usize,
    stayers: Vec<(u32, NodeId)>,
    rising: Rising,
}

const SEARCH_COST: usize = 4;

const DEPARTING: u8 = 1;

const REKEYING: u8 = 2;

#[derive(Clone, Copy, Debug)]
struct Left {
    settle: u64,
    id: NodeId,
    kept_before: u32,
    at: u32,
}

impl Flat {
    pub(super) fn is_valid(&self) -> bool {
        self.valid
    }

    pub(super) fn forget(&mut self) {
        self.valid = false;
        self.ranks.clear();
    }

    pub(super) fn position(&self, rank: Rank) -> usize {
        self.ranks.partition_point(|other| *other < rank)
    }

    pub(super) fn sort_whole(
        &mut self,
        ranked: impl Iterator<Item = (Rank, NodeId)>,
        order: &mut Vec<NodeId>,
    ) {
        let mut keyed = std::mem::take(&mut self.keyed);
        keyed.clear();
        keyed.extend(ranked);
        if !keyed.is_sorted_by_key(|(rank, _)| *rank) {
            keyed.sort_unstable_by_key(|(rank, _)| *rank);
        }
        order.clear();
        order.extend(keyed.iter().map(|(_, id)| *id));
        self.ranks.clear();
        self.ranks.extend(keyed.iter().map(|(rank, _)| *rank));
        self.keyed = keyed;
        self.indexed = false;
        self.valid = true;
    }

    pub(super) fn settle(
        &mut self,
        order: &mut Vec<NodeId>,
        departed: &[NodeId],
        keyed: &[(Rank, NodeId)],
        moved: &mut Vec<NodeId>,
    ) {
        self.settles += 1;
        self.rekeyed = 0;
        let depth = (usize::BITS - order.len().leading_zeros()) as usize;
        match (departed.len() + keyed.len()) * depth * SEARCH_COST <= order.len() {
            true => {
                self.index_settled(order);
                self.locate_leaving(order, departed, keyed);
                self.lift_out(order);
                self.splice_in(order, keyed);
                for &(rank, id) in keyed {
                    self.note_settled(id, rank);
                }
            }
            false => {
                self.indexed = false;
                self.sweep_out(order, departed, keyed);
                self.merge_in(order, keyed);
            }
        }
        self.settle_arrivals(keyed, moved);
    }

    fn index_settled(&mut self, order: &[NodeId]) {
        if self.indexed {
            return;
        }
        for at in 0..order.len() {
            self.note_settled(order[at], self.ranks[at]);
        }
        self.indexed = true;
    }

    fn locate_leaving(&mut self, order: &[NodeId], departed: &[NodeId], keyed: &[(Rank, NodeId)]) {
        let mut gone = std::mem::take(&mut self.gone);
        gone.clear();
        let leaving = departed.iter().chain(keyed.iter().map(|(_, id)| id));
        gone.extend(leaving.filter_map(|id| Some((self.locate(order, *id)? as u32, *id))));
        gone.sort_unstable_by_key(|(at, _)| *at);
        gone.dedup_by_key(|(at, _)| *at);
        self.gone = gone;
    }

    fn lift_out(&mut self, order: &mut Vec<NodeId>) {
        let gone = std::mem::take(&mut self.gone);
        let mut write = gone.first().map_or(order.len(), |(at, _)| *at as usize);
        for (step, &(at, id)) in gone.iter().enumerate() {
            self.note_left(id, at as usize - step, at as usize);
            let from = at as usize + 1;
            let to = gone
                .get(step + 1)
                .map_or(order.len(), |(next, _)| *next as usize);
            order.copy_within(from..to, write);
            self.ranks.copy_within(from..to, write);
            write += to - from;
        }
        order.truncate(write);
        self.ranks.truncate(write);
        self.gone = gone;
    }

    fn splice_in(&mut self, order: &mut Vec<NodeId>, keyed: &[(Rank, NodeId)]) {
        let mut gaps = std::mem::take(&mut self.gaps);
        gaps.clear();
        gaps.extend(keyed.iter().map(|(rank, _)| self.position(*rank) as u32));
        let mut end = order.len();
        order.extend(keyed.iter().map(|(_, id)| *id));
        self.ranks.extend(keyed.iter().map(|(rank, _)| *rank));
        for (arrival, &(rank, id)) in keyed.iter().enumerate().rev() {
            let gap = gaps[arrival] as usize;
            order.copy_within(gap..end, gap + arrival + 1);
            self.ranks.copy_within(gap..end, gap + arrival + 1);
            order[gap + arrival] = id;
            self.ranks[gap + arrival] = rank;
            end = gap;
        }
        self.gaps = gaps;
    }

    fn sweep_out(
        &mut self,
        order: &mut Vec<NodeId>,
        departed: &[NodeId],
        keyed: &[(Rank, NodeId)],
    ) {
        let departing = departed.iter().map(|id| (*id, DEPARTING));
        let leaving = departing.chain(keyed.iter().map(|(_, id)| (*id, REKEYING)));
        for (id, mark) in leaving.clone() {
            let index = id.index as usize;
            if self.leaving.len() <= index {
                self.leaving.resize(index + 1, 0);
            }
            self.leaving[index] |= mark;
        }
        let mut kept = 0;
        for at in 0..order.len() {
            let id = order[at];
            let mark = self.leaving.get(id.index as usize).copied().unwrap_or(0);
            if mark != 0 {
                if mark & REKEYING != 0 {
                    self.note_left(id, kept, at);
                }
                continue;
            }
            order[kept] = id;
            self.ranks[kept] = self.ranks[at];
            kept += 1;
        }
        order.truncate(kept);
        self.ranks.truncate(kept);
        for (id, _) in leaving {
            self.leaving[id.index as usize] = 0;
        }
    }

    fn merge_in(&mut self, order: &mut Vec<NodeId>, keyed: &[(Rank, NodeId)]) {
        self.gaps.clear();
        self.gaps.resize(keyed.len(), 0);
        let (mut kept, mut arriving) = (order.len(), keyed.len());
        order.extend(keyed.iter().map(|(_, id)| *id));
        self.ranks.extend(keyed.iter().map(|(rank, _)| *rank));
        let mut write = order.len();
        while arriving > 0 {
            write -= 1;
            let (rank, id) = keyed[arriving - 1];
            if kept > 0 && self.ranks[kept - 1] > rank {
                order[write] = order[kept - 1];
                self.ranks[write] = self.ranks[kept - 1];
                kept -= 1;
            } else {
                order[write] = id;
                self.ranks[write] = rank;
                arriving -= 1;
                self.gaps[arriving] = kept as u32;
            }
        }
    }

    fn settle_arrivals(&mut self, keyed: &[(Rank, NodeId)], moved: &mut Vec<NodeId>) {
        self.stayers.clear();
        let settle = self.settles;
        if self.rekeyed == 0 {
            return;
        }
        for at in 0..keyed.len() {
            let id = keyed[at].1;
            if let Some(left) = self
                .left
                .get(id.index as usize)
                .filter(|left| left.settle == settle && left.id == id)
            {
                match left.kept_before == self.gaps[at] {
                    true => self.stayers.push((left.at, id)),
                    false => moved.push(id),
                }
            }
        }
        if self.stayers.is_sorted_by_key(|(at, _)| *at) {
            return;
        }
        let stays = self.rising.stays(&self.stayers);
        moved.extend(
            self.stayers
                .iter()
                .zip(stays)
                .filter(|(_, stays)| !**stays)
                .map(|((_, id), _)| *id),
        );
    }

    fn locate(&self, order: &[NodeId], id: NodeId) -> Option<usize> {
        let rank = *self.settled.get(id.index as usize)?;
        let at = self.position(rank);
        (order.get(at) == Some(&id)).then_some(at)
    }

    fn note_left(&mut self, id: NodeId, kept_before: usize, at: usize) {
        self.rekeyed += 1;
        let left = Left {
            settle: self.settles,
            id,
            kept_before: kept_before as u32,
            at: at as u32,
        };
        let index = id.index as usize;
        if self.left.len() <= index {
            self.left.resize(index + 1, left);
        }
        self.left[index] = left;
    }

    fn note_settled(&mut self, id: NodeId, rank: Rank) {
        let index = id.index as usize;
        if self.settled.len() <= index {
            self.settled.resize(index + 1, rank);
        }
        self.settled[index] = rank;
    }
}
