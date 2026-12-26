use std::borrow::Borrow;

use ade_thread::RoundSummary;

use crate::run::{CallAt, Run};

/// How much of an answer's work is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Detail {
    /// Calls that follow one another fold into runs.
    #[default]
    Grouped,
    /// Every call stands on its own.
    Every,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Said(usize),
    Call(CallAt),
    Run(Run),
    Noticed(usize, usize),
}

#[derive(Debug, Default)]
pub struct Outline {
    pieces: Vec<Piece>,
    running: Vec<CallAt>,
}

impl Outline {
    /// Outlines the numbered `rounds` of one answer. Calls of the tools that `stands_alone` names
    /// never join a run.
    #[must_use]
    pub fn new<S: Borrow<RoundSummary>>(
        rounds: impl Iterator<Item = (usize, S)>,
        detail: Detail,
        stands_alone: impl Fn(&str) -> bool,
    ) -> Outline {
        let mut outline = Outline::default();
        let mut open = OpenRun::default();
        for (round, summary) in rounds {
            let summary = summary.borrow();
            if summary.has_text() {
                open.close(&mut outline.pieces);
                outline.pieces.push(Piece::Said(round));
            }
            for (call, outlined) in summary.calls().iter().enumerate() {
                let at = CallAt { round, call };
                if detail == Detail::Every || stands_alone(outlined.tool()) {
                    open.close(&mut outline.pieces);
                    outline.pieces.push(Piece::Call(at));
                    continue;
                }
                open.join(at, outlined.is_running());
                if outlined.is_running() {
                    outline.running.push(at);
                }
            }
            for notice in 0..summary.notices() {
                open.close(&mut outline.pieces);
                outline.pieces.push(Piece::Noticed(round, notice));
            }
        }
        open.close(&mut outline.pieces);
        outline
    }

    #[must_use]
    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// The running calls no piece shows yet: a call joins its run once it finished.
    #[must_use]
    pub fn running(&self) -> &[CallAt] {
        &self.running
    }
}

#[derive(Default)]
struct OpenRun {
    run: Option<Run>,
    has_finished: bool,
}

impl OpenRun {
    fn join(&mut self, at: CallAt, running: bool) {
        self.run.get_or_insert_with(|| Run::new(at)).extend(at);
        self.has_finished |= !running;
    }

    fn close(&mut self, pieces: &mut Vec<Piece>) {
        let OpenRun { run, has_finished } = std::mem::take(self);
        pieces.extend(run.filter(|_| has_finished).map(Piece::Run));
    }
}
