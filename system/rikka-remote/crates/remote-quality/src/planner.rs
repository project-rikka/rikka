use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::budget::{Budget, Rates};
use crate::model::{Class, Model};

const FINEST_FRESH: u8 = 22;
const REFINED: u8 = 18;
const COARSEST: u8 = 46;
const SMALLEST_STEP: u8 = 2;
const INTRA_BORROW: Duration = Duration::from_millis(150);
const INTRA_DELIVERY: Duration = Duration::from_millis(50);
const LEAST_SHARE: f64 = 0.25;
const AIM: f64 = 0.85;
const LIMIT_SLACK: f64 = 1.3;
const SOONEST_RETRY: Duration = Duration::from_millis(10);
const LATEST_RETRY: Duration = Duration::from_secs(1);
const REMEMBERED: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Intra,
    Predicted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub qp: u8,
    pub limit: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refinement {
    Now(Plan),
    Later(Instant),
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coded {
    pub frame: u32,
    pub kind: Kind,
    pub refinement: bool,
    pub qp: Option<u8>,
    pub bytes: usize,
}

#[derive(Debug)]
pub struct Planner {
    budget: Budget,
    model: Model,
    coarsest_shown: Option<u8>,
    history: VecDeque<(u32, Option<u8>)>,
}

impl Planner {
    #[must_use]
    pub fn new(pixels: u32, rates: Rates, now: Instant) -> Planner {
        Planner {
            budget: Budget::new(rates, now),
            model: Model::new(pixels),
            coarsest_shown: None,
            history: VecDeque::new(),
        }
    }

    pub fn set_rates(&mut self, rates: Rates, now: Instant) {
        self.budget.set_rates(rates, now);
    }

    /// Plans a picture of new content.
    ///
    /// However much was saved up, a predicted picture is no larger than what leaves before the
    /// next one is due: a larger one would arrive late and hold the next ones up.
    pub fn fresh(&mut self, kind: Kind, interval: Duration, now: Instant) -> Plan {
        let tokens = self.budget.tokens(now);
        let share = self.budget.over(interval);
        let (afforded, delivery) = match kind {
            Kind::Intra => (
                (tokens + self.budget.over(INTRA_BORROW)).max(share),
                INTRA_DELIVERY.max(interval),
            ),
            Kind::Predicted => ((tokens + share).max(share * LEAST_SHARE), interval),
        };
        let allowance = afforded.min(self.budget.deliverable(delivery) / LIMIT_SLACK);
        let class = match kind {
            Kind::Intra => Class::Intra,
            Kind::Predicted => Class::Predicted,
        };
        let qp = self
            .model
            .qp_for(class, allowance * AIM)
            .ceil()
            .clamp(f64::from(FINEST_FRESH), f64::from(COARSEST)) as u8;
        Plan {
            qp,
            limit: limit(allowance),
        }
    }

    pub fn refinement(&mut self, now: Instant) -> Refinement {
        let Some(shown) = self.coarsest_shown.filter(|shown| *shown > REFINED) else {
            return Refinement::Done;
        };
        let class = Class::Refine { from: shown };
        let tokens = self.budget.tokens(now);
        let mildest = shown.saturating_sub(SMALLEST_STEP).max(REFINED);
        if let Some(qp) =
            (REFINED..=mildest).find(|qp| self.model.bytes(class, *qp) <= tokens * AIM)
        {
            return Refinement::Now(Plan {
                qp,
                limit: limit(tokens),
            });
        }
        let wanted = self.model.bytes(class, mildest) / AIM;
        let wait = self
            .budget
            .until(wanted, now)
            .map_or(LATEST_RETRY, |wait| wait.clamp(SOONEST_RETRY, LATEST_RETRY));
        Refinement::Later(now + wait)
    }

    pub fn coded(&mut self, coded: Coded, now: Instant) {
        self.budget.spend(coded.bytes, now);
        let previous = self.coarsest_shown;
        let shown = match (coded.qp, coded.kind, coded.refinement) {
            (Some(qp), Kind::Intra, _) => Some(qp),
            (Some(qp), Kind::Predicted, true) => previous.map(|shown| shown.min(qp)),
            (Some(qp), Kind::Predicted, false) => Some(previous.map_or(qp, |shown| shown.max(qp))),
            (None, _, _) => None,
        };
        if let Some(qp) = coded.qp {
            let class = match (coded.kind, coded.refinement, previous) {
                (Kind::Intra, _, _) => Some(Class::Intra),
                (Kind::Predicted, false, _) => Some(Class::Predicted),
                (Kind::Predicted, true, Some(from)) => Some(Class::Refine { from }),
                (Kind::Predicted, true, None) => None,
            };
            if let Some(class) = class {
                self.model.learn(class, qp, coded.bytes);
            }
        }
        self.coarsest_shown = shown;
        self.history.push_back((coded.frame, shown));
        if self.history.len() > REMEMBERED {
            self.history.pop_front();
        }
    }

    pub fn rewind(&mut self, shown: Option<u32>) {
        self.coarsest_shown = shown.and_then(|frame| {
            self.history
                .iter()
                .rev()
                .find(|(known, _)| *known == frame)
                .map_or(Some(COARSEST), |(_, shown)| *shown)
        });
    }
}

fn limit(allowance: f64) -> usize {
    (allowance.max(0.0) * LIMIT_SLACK) as usize
}
