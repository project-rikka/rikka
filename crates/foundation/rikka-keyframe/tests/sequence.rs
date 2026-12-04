use std::collections::BTreeMap;

use rikka_keyframe::{Around, Frame, Framed, Segment, Sequence};
use rikka_test_property::{Source, StateMachine, check_machine};

const NEAR: std::ops::RangeInclusive<i64> = -20..=20;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    at: i64,
    value: u32,
}

impl Framed for Key {
    type Frame = i64;

    fn frame(&self) -> i64 {
        self.at
    }
}

#[derive(Debug)]
enum Step {
    Push(Key),
    Move { index: usize, at: i64 },
    Delete(usize),
    Swap(usize, usize),
}

#[derive(Debug)]
enum Operation {
    Insert(Key),
    Remove(i64),
    Edit(Vec<Step>),
    Collect(Vec<Key>),
    Probe(f64),
}

fn frame(source: &mut Source) -> i64 {
    match source.chance(0.9) {
        true => source.int(NEAR),
        false => source.int(..),
    }
}

fn key(source: &mut Source) -> Key {
    Key {
        at: frame(source),
        value: source.int(0..=9),
    }
}

fn rebuilt(keys: &[Key]) -> BTreeMap<i64, Key> {
    keys.iter().map(|key| (key.at, *key)).collect()
}

struct Keys {
    model: BTreeMap<i64, Key>,
    system: Sequence<Key>,
}

impl Keys {
    fn held_at(&self, frame: i64) -> Option<&Key> {
        self.model
            .range(..=frame)
            .next_back()
            .or_else(|| self.model.iter().next())
            .map(|(_, key)| key)
    }

    fn segment_at(&self, at: f64) -> Option<usize> {
        let last = self.model.len().checked_sub(2)?;
        let reached = self
            .model
            .keys()
            .filter(|frame| frame.to_f64() <= at)
            .count();
        Some(reached.saturating_sub(1).min(last))
    }

    fn around(&self, at: f64) -> Option<Around<'_, Key>> {
        let keys: Vec<&Key> = self.model.values().collect();
        let (first, last) = (*keys.first()?, *keys.last()?);
        if at <= first.at.to_f64() {
            return Some(Around::Held(first));
        }
        if at >= last.at.to_f64() {
            return Some(Around::Held(last));
        }
        let index = self.segment_at(at)?;
        let (from, to) = (keys[index], keys[index + 1]);
        let offset = at - from.at.to_f64();
        Some(Around::Between(Segment {
            index,
            from,
            to,
            offset,
            progress: offset / (to.at.to_f64() - from.at.to_f64()),
        }))
    }

    fn agree(&self, before: &Sequence<Key>) {
        let keys: Vec<Key> = self.model.values().copied().collect();
        assert_eq!(self.system.keys(), keys.as_slice());
        assert!(
            self.system
                .keys()
                .windows(2)
                .all(|pair| pair[0].at < pair[1].at)
        );
        assert_eq!(self.system.len(), keys.len());
        assert_eq!(self.system.is_empty(), keys.is_empty());
        assert_eq!(self.system.first(), keys.first());
        assert_eq!(self.system.last(), keys.last());
        assert_eq!(self.system.last_frame(), keys.last().map(|key| key.at));

        let probes = keys
            .iter()
            .flat_map(|key| [key.at.offset(-1), key.at, key.at.offset(1)])
            .chain([i64::MIN, 0, i64::MAX]);
        for frame in probes {
            let below = self.model.range(..frame).count();
            let expected = match self.model.contains_key(&frame) {
                true => Ok(below),
                false => Err(below),
            };
            assert_eq!(self.system.find(frame), expected, "find {frame}");
            assert_eq!(
                self.system.key(frame),
                self.model.get(&frame),
                "key {frame}"
            );
            assert_eq!(
                self.system.held_at(frame),
                self.held_at(frame),
                "held at {frame}"
            );
            let previous = self.model.range(..frame).next_back().map(|(_, key)| key);
            assert_eq!(self.system.previous(frame), previous, "previous {frame}");
            let next = self
                .model
                .range(frame..)
                .find(|(at, _)| **at > frame)
                .map(|(_, key)| key);
            assert_eq!(self.system.next(frame), next, "next {frame}");
        }

        let same = before
            .keys()
            .iter()
            .zip(&keys)
            .take_while(|(one, two)| one == two)
            .count();
        let changed = (same != before.len() || same != keys.len()).then(|| {
            same.checked_sub(1)
                .map_or(0, |index| before.keys()[index].at)
        });
        assert_eq!(self.system.first_change(before), changed);
    }
}

impl StateMachine for Keys {
    type Operation = Operation;

    fn operation(&self, source: &mut Source) -> Operation {
        let len = self.model.len();
        match source.below(5) {
            0 => Operation::Insert(key(source)),
            1 => Operation::Remove(match source.bool() && len > 0 {
                true => *self.model.keys().nth(source.below(len)).expect("in range"),
                false => frame(source),
            }),
            2 => Operation::Edit(source.vec(0..=4, |source| match source.below(4) {
                0 => Step::Push(key(source)),
                1 => Step::Move {
                    index: source.below(len + 1),
                    at: frame(source),
                },
                2 => Step::Delete(source.below(len + 1)),
                _ => Step::Swap(source.below(len + 1), source.below(len + 1)),
            })),
            3 => Operation::Collect(source.vec(0..=8, key)),
            _ => Operation::Probe(source.int(-25..=25i32) as f64 + source.float(0.0..=1.0)),
        }
    }

    fn apply(&mut self, operation: &Operation) {
        let before = self.system.clone();
        match operation {
            Operation::Insert(key) => {
                assert_eq!(self.system.insert(*key), self.model.insert(key.at, *key));
            }
            Operation::Remove(frame) => {
                assert_eq!(self.system.remove(*frame), self.model.remove(frame));
            }
            Operation::Edit(steps) => {
                let edit = |keys: &mut Vec<Key>| {
                    for step in steps {
                        match *step {
                            Step::Push(key) => keys.push(key),
                            Step::Move { index, at } => {
                                if let Some(key) = keys.get_mut(index) {
                                    key.at = at;
                                }
                            }
                            Step::Delete(index) if index < keys.len() => {
                                keys.remove(index);
                            }
                            Step::Swap(one, two) if one.max(two) < keys.len() => {
                                keys.swap(one, two)
                            }
                            Step::Delete(_) | Step::Swap(..) => {}
                        }
                    }
                };
                let mut keys: Vec<Key> = self.model.values().copied().collect();
                edit(&mut keys);
                self.model = rebuilt(&keys);
                self.system.edit(edit);
            }
            Operation::Collect(keys) => {
                self.system = keys.iter().copied().collect();
                self.model = rebuilt(keys);
            }
            Operation::Probe(at) => {
                assert_eq!(
                    self.system.segment_at(*at),
                    self.segment_at(*at),
                    "segment at {at}"
                );
                assert_eq!(self.system.around(*at), self.around(*at), "around {at}");
            }
        }
        self.agree(&before);
    }
}

#[test]
fn sequence_stays_sorted_unique_and_agrees_with_an_ordered_map() {
    check_machine(|| Keys {
        model: BTreeMap::new(),
        system: Sequence::new(),
    });
}
