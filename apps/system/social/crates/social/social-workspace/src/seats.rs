use std::collections::HashMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};

/// One account (or guest) in the sidebar: its service and account id.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SeatId {
    pub service: String,
    pub account: Option<String>,
}

/// The order the person gave the sidebar's accounts, including accounts not
/// listed right now, so they return to where they were.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SeatOrder(Vec<SeatId>);

impl SeatOrder {
    /// Sorts `seats` by this order; seats it does not know keep their
    /// relative order after the known ones.
    #[must_use]
    pub fn arrange<T>(&self, seats: Vec<T>, id: impl Fn(&T) -> SeatId) -> Vec<T> {
        let ranks: HashMap<&SeatId, usize> = self
            .0
            .iter()
            .enumerate()
            .map(|(rank, seat)| (seat, rank))
            .collect();
        let mut ranked: Vec<(usize, T)> = seats
            .into_iter()
            .map(|seat| (ranks.get(&id(&seat)).copied().unwrap_or(usize::MAX), seat))
            .collect();
        ranked.sort_by_key(|(rank, _)| *rank);
        ranked.into_iter().map(|(_, seat)| seat).collect()
    }

    /// Drops a seat that left for good, such as a signed-out account.
    pub fn forget(&mut self, seat: &SeatId) -> bool {
        let held = self.0.len();
        self.0.retain(|kept| kept != seat);
        self.0.len() != held
    }

    /// Moves the `rows` of the `shown` seats before the shown row `before`
    /// (`shown.len()` for the end), keeping each unlisted seat after the seat
    /// it followed.
    pub fn move_rows(&mut self, shown: &[SeatId], rows: Range<usize>, before: usize) {
        if rows.end > shown.len() || before > shown.len() || rows.contains(&before) {
            return;
        }
        let mut order: Vec<SeatId> = shown.to_vec();
        let moved: Vec<SeatId> = order.drain(rows.clone()).collect();
        let at = match before > rows.start {
            true => before - moved.len(),
            false => before,
        };
        order.splice(at..at, moved);
        let mut after: Option<&SeatId> = None;
        for seat in &self.0 {
            if !shown.contains(seat) {
                let at = after
                    .and_then(|anchor| order.iter().position(|placed| placed == anchor))
                    .map_or(0, |anchor| anchor + 1);
                order.insert(at, seat.clone());
            }
            after = Some(seat);
        }
        self.0 = order;
    }
}
