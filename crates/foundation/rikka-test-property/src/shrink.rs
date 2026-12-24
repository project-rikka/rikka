use std::time::{Duration, Instant};

use crate::silence::execute;
use crate::source::Source;

pub(crate) const SHRINK_TIME: Duration = Duration::from_secs(20);
const SPANS: [usize; 5] = [8, 4, 3, 2, 1];
const PAIR_GAPS: [usize; 3] = [1, 2, 3];
const DUPLICATE_POSITIONS: usize = 16;

#[derive(Clone, Debug)]
pub(crate) struct Failure {
    pub(crate) choices: Vec<u64>,
    pub(crate) message: String,
}

impl Failure {
    pub(crate) fn new(mut choices: Vec<u64>, message: String) -> Failure {
        trim(&mut choices);
        Failure { choices, message }
    }

    fn place(&self) -> &str {
        place_in(&self.message)
    }
}

pub(crate) fn shrink(case: &dyn Fn(&mut Source), failure: Failure, within: Duration) -> Failure {
    let mut shrinker = Shrinker {
        case,
        best: failure,
        deadline: Instant::now() + within,
    };
    loop {
        let before = shrinker.best.choices.clone();
        shrinker.delete_spans();
        shrinker.zero_spans();
        shrinker.lower_values();
        shrinker.lower_duplicates();
        shrinker.sort_spans();
        shrinker.move_between_pairs();
        if shrinker.best.choices == before || shrinker.expired() {
            return shrinker.best;
        }
    }
}

fn place_in(message: &str) -> &str {
    message
        .rsplit_once(" at ")
        .map_or(message, |(_, place)| place)
}

fn trim(choices: &mut Vec<u64>) {
    while choices.last() == Some(&0) {
        choices.pop();
    }
}

fn simpler(candidate: &[u64], best: &[u64]) -> bool {
    (candidate.len(), candidate) < (best.len(), best)
}

struct Shrinker<'c> {
    case: &'c dyn Fn(&mut Source),
    best: Failure,
    deadline: Instant,
}

impl Shrinker<'_> {
    fn expired(&self) -> bool {
        Instant::now() >= self.deadline
    }

    fn fails(&mut self, mut candidate: Vec<u64>) -> bool {
        trim(&mut candidate);
        if candidate == self.best.choices {
            return true;
        }
        if !simpler(&candidate, &self.best.choices) || self.expired() {
            return false;
        }
        let mut source = Source::replaying(candidate);
        match execute(self.case, &mut source) {
            Some(message) if place_in(&message) == self.best.place() => {
                self.best = Failure::new(source.into_choices(), message);
                true
            }
            _ => false,
        }
    }

    fn with(&self, change: impl FnOnce(&mut Vec<u64>)) -> Vec<u64> {
        let mut candidate = self.best.choices.clone();
        change(&mut candidate);
        candidate
    }

    fn delete_spans(&mut self) {
        for size in SPANS {
            let mut index = self.best.choices.len().saturating_sub(size);
            loop {
                if index + size <= self.best.choices.len() {
                    let candidate = self.with(|choices| {
                        choices.drain(index..index + size);
                    });
                    if self.fails(candidate) {
                        index = index.min(self.best.choices.len().saturating_sub(size));
                        continue;
                    }
                }
                match index.checked_sub(1) {
                    Some(previous) => index = previous,
                    None => break,
                }
            }
        }
    }

    fn zero_spans(&mut self) {
        for size in SPANS {
            for index in (0..self.best.choices.len().saturating_sub(size - 1)).rev() {
                let Some(span) = self.best.choices.get(index..index + size) else {
                    continue;
                };
                if span.iter().any(|&choice| choice != 0) {
                    let candidate = self.with(|choices| choices[index..index + size].fill(0));
                    self.fails(candidate);
                }
            }
        }
    }

    fn lower_values(&mut self) {
        for index in (0..self.best.choices.len()).rev() {
            let Some(&value) = self.best.choices.get(index) else {
                continue;
            };
            if value == 0 || self.lowered(index, 0) {
                continue;
            }
            let (mut passing, mut failing) = (0, value);
            while passing + 1 < failing {
                let middle = passing + (failing - passing) / 2;
                if self.lowered(index, middle) {
                    failing = middle;
                } else {
                    passing = middle;
                }
            }
        }
    }

    fn lower_duplicates(&mut self) {
        let mut values = self.best.choices.clone();
        values.sort_unstable();
        let mut repeated: Vec<u64> = values
            .windows(2)
            .filter(|pair| pair[0] == pair[1] && pair[0] != 0)
            .map(|pair| pair[0])
            .collect();
        repeated.dedup();
        for value in repeated {
            let at: Vec<usize> = (0..self.best.choices.len())
                .filter(|&index| self.best.choices[index] == value)
                .take(DUPLICATE_POSITIONS)
                .collect();
            self.lower_together(&at, value);
            for (offset, &first) in at.iter().enumerate() {
                for &second in &at[offset + 1..] {
                    self.lower_together(&[first, second], value);
                }
            }
        }
    }

    fn lower_together(&mut self, at: &[usize], value: u64) {
        let base = self.best.choices.clone();
        if at.iter().any(|&index| base.get(index) != Some(&value)) {
            return;
        }
        let replaced = |lower: u64| {
            let mut candidate = base.clone();
            for &index in at {
                candidate[index] = lower;
            }
            candidate
        };
        if self.fails(replaced(0)) {
            return;
        }
        let (mut passing, mut failing) = (0, value);
        while passing + 1 < failing {
            let middle = passing + (failing - passing) / 2;
            if self.fails(replaced(middle)) {
                failing = middle;
            } else {
                passing = middle;
            }
        }
    }

    fn lowered(&mut self, index: usize, value: u64) -> bool {
        if index >= self.best.choices.len() {
            return false;
        }
        let candidate = self.with(|choices| choices[index] = value);
        self.fails(candidate)
    }

    fn sort_spans(&mut self) {
        for size in SPANS.into_iter().filter(|&size| size > 1) {
            for index in (0..self.best.choices.len().saturating_sub(size - 1)).rev() {
                let Some(span) = self.best.choices.get(index..index + size) else {
                    continue;
                };
                if !span.is_sorted() {
                    let candidate =
                        self.with(|choices| choices[index..index + size].sort_unstable());
                    self.fails(candidate);
                }
            }
        }
    }

    fn move_between_pairs(&mut self) {
        for gap in PAIR_GAPS {
            for first in (0..self.best.choices.len().saturating_sub(gap)).rev() {
                let base = self.best.choices.clone();
                let Some((&from, &to)) = base.get(first).zip(base.get(first + gap)) else {
                    continue;
                };
                if from == 0 {
                    continue;
                }
                let moved = |amount: u64| {
                    let mut candidate = base.clone();
                    candidate[first] = from - amount;
                    candidate[first + gap] = to.saturating_add(amount);
                    candidate
                };
                if self.fails(moved(from)) {
                    continue;
                }
                let (mut failing, mut passing) = (0, from);
                while failing + 1 < passing {
                    let middle = failing + (passing - failing) / 2;
                    if self.fails(moved(middle)) {
                        failing = middle;
                    } else {
                        passing = middle;
                    }
                }
            }
        }
    }
}
