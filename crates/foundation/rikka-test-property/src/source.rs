use std::ops::{Bound, Range, RangeBounds, RangeInclusive};

use crate::numbers::{Float, Int};
use crate::random::SplitMix;
use crate::text;

const SMALL_DRAW: u64 = 32;
const MUTATIONS: RangeInclusive<usize> = 0..=8;
const MUTATION_SPAN: usize = 16;
const HEAD: usize = 4096;
const REPLACED_NUMBERS: RangeInclusive<usize> = 1..=4;
const AWKWARD_NUMBERS: [&str; 18] = [
    "0",
    "1",
    "-1",
    "2",
    "3",
    "255",
    "65535",
    "65536",
    "1000000",
    "2147483647",
    "4294967295",
    "4294967296",
    "9223372036854775807",
    "18446744073709551615",
    "0.5",
    "1e38",
    "-1e38",
    "1e-45",
];
const UNEXPECTED: f64 = 0.2;
const UNIT_STEPS: u64 = 1 << 53;

/// A file with something wrong in it, shown by its length alone when a property fails.
pub struct Damaged(pub Vec<u8>);

impl Damaged {
    /// The text these bytes hold, with U+FFFD for what is none.
    #[must_use]
    pub fn into_text(self) -> String {
        String::from_utf8_lossy(&self.0).into_owned()
    }
}

impl std::fmt::Debug for Damaged {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} damaged bytes", self.0.len())
    }
}

#[derive(Debug)]
enum Mode {
    Random(SplitMix),
    Replay(Vec<u64>),
}

#[derive(Debug)]
pub struct Source {
    mode: Mode,
    choices: Option<Vec<u64>>,
}

impl Source {
    #[must_use]
    pub fn from_seed(seed: u64) -> Source {
        Source {
            mode: Mode::Random(SplitMix::new(seed)),
            choices: None,
        }
    }

    pub(crate) fn recording(seed: u64) -> Source {
        Source {
            mode: Mode::Random(SplitMix::new(seed)),
            choices: Some(Vec::new()),
        }
    }

    pub(crate) fn replaying(choices: Vec<u64>) -> Source {
        Source {
            mode: Mode::Replay(choices),
            choices: Some(Vec::new()),
        }
    }

    pub(crate) fn into_choices(self) -> Vec<u64> {
        self.choices.unwrap_or_default()
    }

    fn draw(&mut self, max: u64, random: impl FnOnce(&mut SplitMix) -> u64) -> u64 {
        let index = self.choices.as_ref().map_or(0, Vec::len);
        let value = match &mut self.mode {
            Mode::Random(generator) => random(generator).min(max),
            Mode::Replay(prefix) => prefix.get(index).map_or(0, |&value| value.min(max)),
        };
        if let Some(choices) = &mut self.choices {
            choices.push(value);
        }
        value
    }

    fn uniform(&mut self, max: u64) -> u64 {
        self.draw(max, |random| random.upto(max))
    }

    fn random_target(&mut self, low: usize, high: usize) -> usize {
        match &mut self.mode {
            Mode::Random(random) => low + random.upto((high - low) as u64) as usize,
            Mode::Replay(_) => low,
        }
    }

    pub fn below(&mut self, bound: usize) -> usize {
        match bound {
            0 => 0,
            _ => self.uniform(bound as u64 - 1) as usize,
        }
    }

    pub fn int<T: Int>(&mut self, range: impl RangeBounds<T>) -> T {
        let low = match range.start_bound() {
            Bound::Included(&value) => value.to_i128(),
            Bound::Excluded(&value) => value.to_i128() + 1,
            Bound::Unbounded => T::LOWEST,
        };
        let high = match range.end_bound() {
            Bound::Included(&value) => value.to_i128(),
            Bound::Excluded(&value) => value.to_i128() - 1,
            Bound::Unbounded => T::HIGHEST,
        };
        assert!(low <= high, "int range is empty");
        let span = Span::new(low, high);
        let max = (high - low) as u64;
        let drawn = self.draw(max, |random| match random.upto(7) {
            0 => {
                let edges = [low, high, span.origin + 1, span.origin - 1];
                span.draw_for(edges[random.upto(3) as usize].clamp(low, high))
            }
            1 => random.upto(max.min(SMALL_DRAW)),
            _ => random.upto(max),
        });
        T::from_i128(span.value(drawn))
    }

    pub fn bool(&mut self) -> bool {
        self.uniform(1) == 1
    }

    pub fn chance(&mut self, probability: f64) -> bool {
        self.draw(1, |random| u64::from(random.chance(probability))) == 1
    }

    pub fn float<F: Float>(&mut self, range: RangeInclusive<F>) -> F {
        let (low, high) = (range.start().to_f64(), range.end().to_f64());
        assert!(
            low.is_finite() && high.is_finite() && low <= high,
            "float range must be finite and ordered"
        );
        let steps = self.draw(UNIT_STEPS, |random| match random.upto(7) {
            0 => [0, UNIT_STEPS][random.upto(1) as usize],
            1 if low < 0.0 && high > 0.0 => (-low / (high - low) * UNIT_STEPS as f64) as u64,
            _ => random.upto(UNIT_STEPS),
        });
        let t = steps as f64 / UNIT_STEPS as f64;
        F::from_f64((low * (1.0 - t) + high * t).clamp(low, high))
    }

    pub fn any_float<F: Float>(&mut self) -> F {
        let specials = F::SPECIALS.len() as u64;
        let drawn = self.draw(u64::MAX, |random| match random.upto(3) {
            0 => random.upto(specials - 1),
            _ => random.next_u64().saturating_add(specials),
        });
        match drawn.checked_sub(specials) {
            Some(bits) => F::from_low_bits(bits),
            None => F::SPECIALS[drawn as usize],
        }
    }

    pub fn pick<T: Clone>(&mut self, items: &[T]) -> T {
        assert!(!items.is_empty(), "pick needs at least one item");
        items[self.below(items.len())].clone()
    }

    pub fn weighted<T: Clone>(&mut self, items: &[(u32, T)]) -> T {
        let total: u64 = items.iter().map(|(weight, _)| u64::from(*weight)).sum();
        assert!(total > 0, "weighted needs a positive total weight");
        let index = self.draw(items.len() as u64 - 1, |random| {
            let mut ticket = random.upto(total - 1);
            items
                .iter()
                .position(|(weight, _)| match ticket.checked_sub(u64::from(*weight)) {
                    Some(rest) => {
                        ticket = rest;
                        false
                    }
                    None => true,
                })
                .unwrap_or(0) as u64
        });
        items[index as usize].1.clone()
    }

    pub fn vec<T>(
        &mut self,
        len: impl RangeBounds<usize>,
        mut item: impl FnMut(&mut Source) -> T,
    ) -> Vec<T> {
        let (low, high) = lengths(len);
        let target = self.random_target(low, high);
        let mut items = Vec::new();
        while items.len() < high {
            let wanted = items.len() < target;
            if items.len() >= low && self.draw(1, |_| u64::from(wanted)) == 0 {
                break;
            }
            items.push(item(self));
        }
        items
    }

    pub fn bytes(&mut self, len: impl RangeBounds<usize>) -> Vec<u8> {
        self.vec(len, |source| source.int(..))
    }

    pub fn char(&mut self) -> char {
        let index = self.draw(text::alphabet_len() - 1, text::random_index);
        text::char_at(index)
    }

    pub fn string(&mut self, len: impl RangeBounds<usize>) -> String {
        self.vec(len, Source::char).into_iter().collect()
    }

    /// `len` of the `pieces` a format is made of, joined in any order, with random characters in
    /// the place of some, so that its syntax also meets what it does not expect.
    pub fn text_of(&mut self, pieces: &[&str], len: impl RangeBounds<usize>) -> String {
        self.vec(len, |source| match source.chance(UNEXPECTED) {
            true => source.string(1..=4),
            false => source.pick(pieces).to_owned(),
        })
        .concat()
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for index in (1..items.len()).rev() {
            let other = index - self.below(index + 1);
            items.swap(index, other);
        }
    }

    pub fn subsequence<T: Clone>(&mut self, items: &[T]) -> Vec<T> {
        items.iter().filter(|_| self.bool()).cloned().collect()
    }

    pub fn mutate(&mut self, original: &[u8]) -> Vec<u8> {
        let mut bytes = original.to_vec();
        self.vec(MUTATIONS, |source| source.mutation(&mut bytes));
        bytes
    }

    /// `original` mutated anywhere, mutated among its first few kilobytes, where formats keep
    /// their headers, or cut short.
    pub fn damage(&mut self, original: &[u8]) -> Damaged {
        Damaged(match self.below(4) {
            0 => self.mutate(original),
            1 => original[..self.below(original.len() + 1)].to_vec(),
            _ => {
                let (head, rest) = original.split_at(HEAD.min(original.len()));
                let mut bytes = self.mutate(head);
                bytes.extend_from_slice(rest);
                bytes
            }
        })
    }

    /// A file of a text format damaged as `damage` or `mutate_numbers` does.
    pub fn damage_text(&mut self, original: &str) -> Damaged {
        match self.bool() {
            true => Damaged(self.mutate_numbers(original).into_bytes()),
            false => self.damage(original.as_bytes()),
        }
    }

    /// `text` with a few of its numbers replaced by awkward ones, so that a text format still
    /// parses and its counts, indices and sizes are what is wrong.
    pub fn mutate_numbers(&mut self, text: &str) -> String {
        let spans = number_spans(text);
        let mut replaced: Vec<(usize, &str)> = self.vec(REPLACED_NUMBERS, |source| {
            (source.below(spans.len()), source.pick(&AWKWARD_NUMBERS))
        });
        replaced.sort_unstable_by_key(|&(span, _)| span);
        replaced.dedup_by_key(|&mut (span, _)| span);
        let mut mutated = String::with_capacity(text.len());
        let mut copied = 0;
        for (span, number) in replaced {
            let Some(span) = spans.get(span) else {
                break;
            };
            mutated.push_str(&text[copied..span.start]);
            mutated.push_str(number);
            copied = span.end;
        }
        mutated.push_str(&text[copied..]);
        mutated
    }

    fn mutation(&mut self, bytes: &mut Vec<u8>) {
        let kind = self.below(6);
        let at = self.below(bytes.len() + 1);
        let span = self.below(MUTATION_SPAN.min(bytes.len() - at) + 1);
        match kind {
            0 if at < bytes.len() => bytes[at] ^= 1 << self.below(8),
            1 if at < bytes.len() => bytes[at] = self.int(..),
            2 => bytes.truncate(at),
            3 => {
                bytes.drain(at..at + span);
            }
            4 => {
                let inserted = self.bytes(1..=MUTATION_SPAN);
                bytes.splice(at..at, inserted);
            }
            5 => {
                let copied = bytes[at..at + span].to_vec();
                let to = self.below(bytes.len() + 1);
                bytes.splice(to..to, copied);
            }
            _ => {}
        }
    }
}

fn number_spans(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let continues_word =
            at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
        let starts = bytes[at].is_ascii_digit()
            || (bytes[at] == b'-' && bytes.get(at + 1).is_some_and(u8::is_ascii_digit));
        if !starts || continues_word {
            at += 1;
            continue;
        }
        let length = bytes[at..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit() || b"+-.eE".contains(byte))
            .count();
        spans.push(at..at + length);
        at += length;
    }
    spans
}

fn lengths(len: impl RangeBounds<usize>) -> (usize, usize) {
    let low = match len.start_bound() {
        Bound::Included(&value) => value,
        Bound::Excluded(&value) => value + 1,
        Bound::Unbounded => 0,
    };
    let high = match len.end_bound() {
        Bound::Included(&value) => value,
        Bound::Excluded(&value) => value.checked_sub(1).expect("length range is empty"),
        Bound::Unbounded => panic!("length range needs an upper bound"),
    };
    assert!(low <= high, "length range is empty");
    (low, high)
}

#[derive(Clone, Copy)]
struct Span {
    origin: i128,
    up: u128,
    down: u128,
}

impl Span {
    fn new(low: i128, high: i128) -> Span {
        let origin = 0i128.clamp(low, high);
        Span {
            origin,
            up: (high - origin) as u128,
            down: (origin - low) as u128,
        }
    }

    fn value(self, drawn: u64) -> i128 {
        let drawn = u128::from(drawn);
        let both = self.up.min(self.down);
        if drawn <= 2 * both {
            return match drawn % 2 {
                1 => self.origin + drawn.div_ceil(2) as i128,
                _ => self.origin - (drawn / 2) as i128,
            };
        }
        let rest = (drawn - 2 * both) as i128;
        match self.up > self.down {
            true => self.origin + both as i128 + rest,
            false => self.origin - both as i128 - rest,
        }
    }

    fn draw_for(self, value: i128) -> u64 {
        let both = self.up.min(self.down);
        let distance = value.abs_diff(self.origin);
        let drawn = if distance == 0 {
            0
        } else if distance > both {
            2 * both + (distance - both)
        } else if value > self.origin {
            2 * distance - 1
        } else {
            2 * distance
        };
        drawn as u64
    }
}
