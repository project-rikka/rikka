use std::borrow::Borrow;

use ade_thread::{Call, Round};

/// Where a call stands in its answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CallAt {
    pub round: usize,
    pub call: usize,
}

impl CallAt {
    #[must_use]
    pub fn of<R: Borrow<Round>>(self, rounds: &[R]) -> Option<&Call> {
        rounds.get(self.round)?.borrow().calls().get(self.call)
    }
}

/// Calls that follow one another with nothing between them. A run keeps its first call while it
/// grows, so that call names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Run {
    first: CallAt,
    last: CallAt,
}

impl Run {
    pub(crate) fn new(at: CallAt) -> Run {
        Run {
            first: at,
            last: at,
        }
    }

    pub(crate) fn extend(&mut self, at: CallAt) {
        self.last = at;
    }

    #[must_use]
    pub fn first(self) -> CallAt {
        self.first
    }

    /// The finished calls of the run, in order.
    pub fn finished<R: Borrow<Round>>(self, rounds: &[R]) -> impl Iterator<Item = &Call> {
        let Run { first, last } = self;
        rounds
            .iter()
            .enumerate()
            .take(last.round + 1)
            .skip(first.round)
            .flat_map(move |(round, content)| {
                let from = match round == first.round {
                    true => first.call,
                    false => 0,
                };
                let upto = match round == last.round {
                    true => last.call + 1,
                    false => usize::MAX,
                };
                content.borrow().calls().iter().take(upto).skip(from)
            })
            .filter(|call| !call.is_running())
    }
}
