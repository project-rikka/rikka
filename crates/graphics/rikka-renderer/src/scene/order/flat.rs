use crate::scene::node::{NodeId, Rank};

#[derive(Debug, Default)]
pub(super) struct Flat {
    valid: bool,
    ranks: Vec<Rank>,
    keyed: Vec<(Rank, NodeId)>,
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
        let keyed = &mut self.keyed;
        keyed.clear();
        keyed.extend(ranked);
        if !keyed.is_sorted_by_key(|(rank, _)| *rank) {
            keyed.sort_unstable_by_key(|(rank, _)| *rank);
        }
        order.clear();
        order.extend(keyed.iter().map(|(_, id)| *id));
        self.ranks.clear();
        self.ranks.extend(keyed.iter().map(|(rank, _)| *rank));
        self.valid = true;
    }

    pub(super) fn retain(&mut self, order: &mut Vec<NodeId>, dropped: impl Fn(NodeId) -> bool) {
        let mut kept = 0;
        for at in 0..order.len() {
            let id = order[at];
            if dropped(id) {
                continue;
            }
            order[kept] = id;
            self.ranks[kept] = self.ranks[at];
            kept += 1;
        }
        order.truncate(kept);
        self.ranks.truncate(kept);
    }

    pub(super) fn merge(
        &mut self,
        order: &mut Vec<NodeId>,
        keyed: &[(Rank, NodeId)],
        drops: bool,
        dropped: impl Fn(NodeId) -> bool,
    ) {
        if drops {
            self.retain(order, dropped);
        }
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
            }
        }
    }
}
