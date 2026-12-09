use std::cell::RefCell;
use std::time::{Duration, Instant};

use rikka_text_unicode::{nfkc, nfkc_into};
use rikka_types::{Key, Modifiers};

const PAUSE: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub(crate) struct Typeahead {
    typed: String,
    last: Option<Instant>,
}

#[derive(Clone, Copy, Debug)]
pub struct Typed<'a> {
    wanted: &'a str,
    normalized: &'a RefCell<String>,
}

impl Typed<'_> {
    pub fn matches(&self, label: &str) -> bool {
        if label.is_ascii() {
            let wanted = self.wanted.as_bytes();
            return label
                .as_bytes()
                .get(..wanted.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(wanted));
        }
        let mut normalized = self.normalized.borrow_mut();
        normalized.clear();
        nfkc_into(label, &mut normalized);
        let mut folded = normalized.chars().flat_map(char::to_lowercase);
        self.wanted
            .chars()
            .all(|letter| folded.next() == Some(letter))
    }
}

impl Typeahead {
    fn is_typing(&self, now: Instant) -> bool {
        !self.typed.is_empty()
            && self
                .last
                .is_some_and(|last| now.saturating_duration_since(last) < PAUSE)
    }

    pub(crate) fn letter(&self, key: Key, modifiers: Modifiers, now: Instant) -> Option<char> {
        if modifiers.control || modifiers.alt || modifiers.logo {
            return None;
        }
        match key {
            Key::Char(letter) if !letter.is_control() => Some(letter),
            Key::Space if self.is_typing(now) => Some(' '),
            _ => None,
        }
    }

    pub(crate) fn push(&mut self, letter: char, now: Instant) {
        if !self.is_typing(now) {
            self.typed.clear();
        }
        let mut buffer = [0; 4];
        let normalized = nfkc(letter.encode_utf8(&mut buffer));
        self.typed
            .extend(normalized.chars().flat_map(char::to_lowercase));
        self.last = Some(now);
    }

    pub(crate) fn find(
        &self,
        count: usize,
        from: Option<usize>,
        matches: impl Fn(usize, &Typed<'_>) -> bool,
    ) -> Option<usize> {
        let mut letters = self.typed.chars();
        let first = letters.next()?;
        let repeated = letters.all(|letter| letter == first);
        let normalized = RefCell::new(String::new());
        let typed = Typed {
            wanted: match repeated {
                true => &self.typed[..first.len_utf8()],
                false => &self.typed,
            },
            normalized: &normalized,
        };
        let start = match (from, repeated) {
            (Some(index), true) => index + 1,
            (Some(index), false) => index,
            (None, _) => 0,
        };
        (0..count)
            .map(|step| (start + step) % count)
            .find(|index| matches(*index, &typed))
    }
}
