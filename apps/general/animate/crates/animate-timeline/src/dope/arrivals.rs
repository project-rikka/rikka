use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_ui::{hash_of, motion};
use rustc_hash::{FxHashMap, FxHashSet};

use super::hit::row_keys;
use crate::layout::Row;
use crate::state::Board;

const LIMIT: usize = 24;
const ARRIVE: &str = "animate.dope.arrive";
const DEPART: &str = "animate.dope.depart";
const SETTLED: f32 = 1.0;

pub(super) type Mark = (u64, u32);

#[derive(Debug, Default)]
pub(super) struct Arrivals {
    sheet: usize,
    primed: bool,
    keys: FxHashSet<Mark>,
    coming: Vec<Mark>,
    going: Vec<Mark>,
}

#[derive(Debug, Default)]
pub(crate) struct Pops {
    arrived: FxHashMap<Mark, f32>,
    departed: Vec<(Mark, f32)>,
}

impl Pops {
    pub(super) fn arrival(&self, mark: Mark) -> f32 {
        self.arrived.get(&mark).copied().unwrap_or(SETTLED)
    }

    pub(super) fn departures(&self, lane: u64) -> impl Iterator<Item = (u32, f32)> + '_ {
        self.departed
            .iter()
            .filter(move |((owner, _), _)| *owner == lane)
            .map(|((_, frame), shown)| (*frame, *shown))
    }
}

pub(super) fn lane_of(board: &Board, row: Row) -> Option<u64> {
    match row {
        Row::Track(group, track) => Some(hash_of(&board.sheet.groups()[group].tracks[track].lane)),
        Row::Sound | Row::Pour | Row::Hold(_) | Row::Group(_) => None,
    }
}

fn marks(board: &Board) -> FxHashSet<Mark> {
    let mut marks = FxHashSet::default();
    for (group, owner) in board.sheet.groups().iter().enumerate() {
        for track in 0..owner.tracks.len() {
            let row = Row::Track(group, track);
            if let Some(lane) = lane_of(board, row) {
                marks.extend(row_keys(board, row).iter().map(|frame| (lane, *frame)));
            }
        }
    }
    marks
}

impl Arrivals {
    pub(super) fn update(&mut self, ctx: &mut PaintCtx<'_>, board: &Board) -> Pops {
        let sheet = Arc::as_ptr(&board.sheet) as usize;
        if sheet != self.sheet {
            self.sheet = sheet;
            let now = marks(board);
            if self.primed {
                let added: Vec<Mark> = now.difference(&self.keys).copied().collect();
                let removed: Vec<Mark> = self.keys.difference(&now).copied().collect();
                if added.len() + removed.len() <= LIMIT {
                    for mark in removed {
                        ctx.jump((DEPART, mark), SETTLED);
                        self.going.push(mark);
                    }
                    self.coming.extend(added);
                }
            }
            self.primed = true;
            self.keys = now;
        }
        let mut pops = Pops::default();
        self.coming.retain(|mark| {
            let shown = ctx.progress((ARRIVE, *mark), true, motion::ARRIVAL, motion::ARRIVAL);
            let done = shown >= SETTLED;
            if done {
                ctx.restart((ARRIVE, *mark));
            } else {
                pops.arrived.insert(*mark, shown);
            }
            !done
        });
        self.going.retain(|mark| {
            let shown = ctx.progress((DEPART, *mark), false, motion::POP_OUT, motion::POP_OUT);
            let done = shown <= 0.0;
            if done {
                ctx.restart((DEPART, *mark));
            } else {
                pops.departed.push((*mark, shown));
            }
            !done
        });
        pops
    }
}
