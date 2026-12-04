use crate::scene::node::NodeId;

use super::ABSENT;

#[derive(Debug, Default)]
pub(super) struct Rising {
    stood: Vec<u32>,
    ranked: Vec<(u32, NodeId)>,
    tails: Vec<u32>,
    before: Vec<u32>,
    stays: Vec<bool>,
}

impl Rising {
    pub(super) fn moved<'a>(
        &'a mut self,
        old: &[NodeId],
        new: &[NodeId],
        places: usize,
    ) -> Option<impl Iterator<Item = NodeId> + 'a> {
        let Rising {
            stood,
            ranked,
            tails,
            before,
            stays,
        } = self;
        if stood.len() < places {
            stood.resize(places, ABSENT);
        }
        for (at, id) in old.iter().enumerate() {
            if let Some(slot) = stood.get_mut(id.index as usize) {
                *slot = at as u32;
            }
        }
        ranked.clear();
        for id in new {
            let at = stood.get(id.index as usize).copied().unwrap_or(ABSENT);
            if at != ABSENT && old[at as usize] == *id {
                ranked.push((at, *id));
            }
        }
        for id in old {
            if let Some(slot) = stood.get_mut(id.index as usize) {
                *slot = ABSENT;
            }
        }
        if ranked.is_sorted_by_key(|(at, _)| *at) {
            return None;
        }
        longest_rising(ranked, tails, before, stays);
        Some(
            ranked
                .iter()
                .zip(stays.iter())
                .filter(|(_, stays)| !**stays)
                .map(|((_, id), _)| *id),
        )
    }

    pub(super) fn stays(&mut self, ranked: &[(u32, NodeId)]) -> &[bool] {
        longest_rising(ranked, &mut self.tails, &mut self.before, &mut self.stays);
        &self.stays
    }
}

fn longest_rising(
    ranked: &[(u32, NodeId)],
    tails: &mut Vec<u32>,
    before: &mut Vec<u32>,
    stays: &mut Vec<bool>,
) {
    tails.clear();
    before.clear();
    before.resize(ranked.len(), ABSENT);
    for (index, (at, _)) in ranked.iter().enumerate() {
        let reach = tails.partition_point(|tail| ranked[*tail as usize].0 < *at);
        if reach > 0 {
            before[index] = tails[reach - 1];
        }
        match tails.get_mut(reach) {
            Some(tail) => *tail = index as u32,
            None => tails.push(index as u32),
        }
    }
    stays.clear();
    stays.resize(ranked.len(), false);
    let mut at = tails.last().copied().unwrap_or(ABSENT);
    while at != ABSENT {
        stays[at as usize] = true;
        at = before[at as usize];
    }
}
