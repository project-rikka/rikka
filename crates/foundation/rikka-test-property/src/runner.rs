use std::cell::RefCell;
use std::fmt::Debug;
use std::ops::{Bound, RangeBounds};
use std::panic::Location;
use std::time::{Duration, Instant};

use crate::identity::{Identity, encode};
use crate::machine::StateMachine;
use crate::random::SplitMix;
use crate::shrink::{Failure, SHRINK_TIME, shrink};
use crate::silence::execute;
use crate::source::Source;

const DEFAULT_CASES: usize = 128;
const DEFAULT_STEPS: (usize, usize) = (1, 48);
const SECONDS: &str = "RIKKA_PROPERTY_SECONDS";

#[derive(Clone, Copy, Debug)]
#[must_use]
pub struct Property {
    cases: usize,
    steps: (usize, usize),
}

impl Default for Property {
    fn default() -> Self {
        Self::new()
    }
}

impl Property {
    pub const fn new() -> Property {
        Property {
            cases: DEFAULT_CASES,
            steps: DEFAULT_STEPS,
        }
    }

    pub const fn cases(mut self, cases: usize) -> Property {
        self.cases = cases;
        self
    }

    pub fn steps(mut self, steps: impl RangeBounds<usize>) -> Property {
        let low = match steps.start_bound() {
            Bound::Included(&low) => low,
            Bound::Excluded(&low) => low + 1,
            Bound::Unbounded => 0,
        };
        let high = match steps.end_bound() {
            Bound::Included(&high) => high,
            Bound::Excluded(&high) => high.saturating_sub(1),
            Bound::Unbounded => panic!("step range needs an upper bound"),
        };
        assert!(low <= high, "step range is empty");
        self.steps = (low, high);
        self
    }

    #[track_caller]
    pub fn check<T: Debug>(self, generate: impl Fn(&mut Source) -> T, property: impl Fn(T)) {
        let identity = Identity::new(Location::caller());
        let case = |source: &mut Source| property(generate(source));
        let describe = |choices: &[u64]| {
            let shown = RefCell::new(None);
            let mut source = Source::replaying(choices.to_vec());
            let failed = execute(
                &|source| *shown.borrow_mut() = Some(format!("{:?}", generate(source))),
                &mut source,
            );
            match (shown.into_inner(), failed) {
                (Some(shown), _) => format!("input: {shown}"),
                (None, failed) => {
                    format!("input: generator panicked: {}", failed.unwrap_or_default())
                }
            }
        };
        self.run(&identity, &case, &describe);
    }

    #[track_caller]
    pub fn check_machine<M: StateMachine>(self, new: impl Fn() -> M) {
        let identity = Identity::new(Location::caller());
        let (low, high) = self.steps;
        let case = |source: &mut Source| {
            let mut machine = new();
            source.vec(low..=high, |source| {
                let operation = machine.operation(source);
                machine.apply(&operation);
            });
        };
        let describe = |choices: &[u64]| {
            let operations = RefCell::new(Vec::new());
            let mut source = Source::replaying(choices.to_vec());
            execute(
                &|source| {
                    let mut machine = new();
                    source.vec(low..=high, |source| {
                        let operation = machine.operation(source);
                        operations.borrow_mut().push(format!("{operation:?}"));
                        machine.apply(&operation);
                    });
                },
                &mut source,
            );
            format!("operations: [{}]", operations.into_inner().join(", "))
        };
        self.run(&identity, &case, &describe);
    }

    fn run(
        self,
        identity: &Identity,
        case: &dyn Fn(&mut Source),
        describe: &dyn Fn(&[u64]) -> String,
    ) {
        let attempt = |mut source: Source| {
            execute(case, &mut source).map(|message| Failure::new(source.into_choices(), message))
        };
        if let Some(choices) = identity.replay() {
            if let Some(failure) = attempt(Source::replaying(choices)) {
                report(
                    identity,
                    case,
                    describe,
                    "the replayed case".to_owned(),
                    failure,
                    asked_time().unwrap_or(SHRINK_TIME),
                );
            }
            return;
        }
        for (index, choices) in identity.stored().into_iter().enumerate() {
            if let Some(failure) = attempt(Source::replaying(choices)) {
                let path = identity.regressions().unwrap_or_default();
                let origin = format!("stored case {} of {}", index + 1, path.display());
                report(identity, case, describe, origin, failure, SHRINK_TIME);
            }
        }
        let mut seeds = SplitMix::new(identity.seed());
        let searching = asked_time().map(|time| Instant::now() + time);
        for index in (0..).take_while(|&index| {
            index < self.cases || searching.is_some_and(|until| Instant::now() < until)
        }) {
            let source = match index {
                0 => Source::replaying(Vec::new()),
                _ => Source::recording(seeds.next_u64()),
            };
            if let Some(failure) = attempt(source) {
                let origin = format!("case {} of {}", index + 1, self.cases.max(index + 1));
                report(identity, case, describe, origin, failure, SHRINK_TIME);
            }
        }
    }
}

fn asked_time() -> Option<Duration> {
    let seconds = std::env::var(SECONDS).ok()?;
    let seconds = seconds
        .parse()
        .unwrap_or_else(|_| panic!("{SECONDS} is not a number of seconds: {seconds}"));
    Some(Duration::from_secs(seconds))
}

fn report(
    identity: &Identity,
    case: &dyn Fn(&mut Source),
    describe: &dyn Fn(&[u64]) -> String,
    origin: String,
    failure: Failure,
    shrinking: Duration,
) -> ! {
    let first = failure.message.clone();
    let shrunk = shrink(case, failure, shrinking);
    let mut lines = vec![
        format!("property {} failed on {origin}", identity.test),
        describe(&shrunk.choices),
        format!("panic: {}", shrunk.message),
    ];
    if first != shrunk.message {
        lines.push(format!("first panic: {first}"));
    }
    lines.push(format!(
        "replay: {}",
        identity.reproduction(&shrunk.choices)
    ));
    if let Some(path) = identity.regressions() {
        lines.push(format!(
            "keep: add the line {} to {}",
            encode(&shrunk.choices),
            path.display()
        ));
    }
    panic!("{}", lines.join("\n"));
}

#[track_caller]
pub fn check<T: Debug>(generate: impl Fn(&mut Source) -> T, property: impl Fn(T)) {
    Property::new().check(generate, property);
}

#[track_caller]
pub fn check_machine<M: StateMachine>(new: impl Fn() -> M) {
    Property::new().check_machine(new);
}
