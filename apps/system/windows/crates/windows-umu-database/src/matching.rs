use rikka_fuzzy::{Haystack, Needle};

use crate::query::{Query, Reason, Score};
use crate::record::{Record, file_name};

const EXACT_TITLE: u8 = 100;
const ACRONYM: u8 = 90;
const EXECUTABLE_WITH_TITLE: u8 = 95;
const EXECUTABLE_ALONE: u8 = 70;
const WORDS_BASE: u8 = 70;
const WORDS_RANGE: f32 = 25.0;
const PARTIAL_BASE: f32 = 10.0;
const PARTIAL_RANGE: f32 = 35.0;
const FUZZY: u8 = 40;
const FUZZY_QUALITY: f32 = 0.5;
const PREFIX_MIN: usize = 3;
const WEAKEST: u8 = 30;
const STOP_WORD: &str = "the";

struct Title {
    words: Vec<String>,
}

impl Title {
    fn new(text: &str) -> Title {
        let mut words = Vec::new();
        let mut word = String::new();
        let flush = |word: &mut String, words: &mut Vec<String>| {
            if !word.is_empty() {
                words.push(std::mem::take(word));
            }
        };
        for letter in text.chars() {
            match letter {
                '\'' | '\u{2019}' => {}
                '&' => {
                    flush(&mut word, &mut words);
                    words.push("and".to_owned());
                }
                letter if letter.is_alphanumeric() => word.extend(letter.to_lowercase()),
                _ => flush(&mut word, &mut words),
            }
        }
        flush(&mut word, &mut words);
        if words.first().is_some_and(|word| word == STOP_WORD) {
            words.remove(0);
        }
        Title { words }
    }

    fn text(&self) -> String {
        self.words.join(" ")
    }

    fn compact(&self) -> String {
        self.words.concat()
    }

    fn letters(&self) -> usize {
        self.words.iter().map(|word| word.chars().count()).sum()
    }
}

pub(crate) struct Entry {
    text: String,
    words: Vec<String>,
    letters: usize,
    haystack: Haystack,
    acronym: Option<String>,
    executable: Option<String>,
}

impl Entry {
    pub(crate) fn new(record: &Record) -> Entry {
        let title = Title::new(&record.title);
        let text = title.text();
        Entry {
            haystack: Haystack::new(&text),
            letters: title.letters(),
            words: title.words,
            text,
            acronym: record
                .acronym
                .as_deref()
                .map(|acronym| Title::new(acronym).compact())
                .filter(|acronym| !acronym.is_empty()),
            executable: record
                .executable_name()
                .map(|name| name.to_lowercase())
                .filter(|name| !name.is_empty()),
        }
    }
}

pub(crate) struct Verdict {
    pub(crate) score: Score,
    pub(crate) reason: Reason,
    pub(crate) closeness: Option<rikka_fuzzy::Score>,
}

pub(crate) struct Probe {
    title: Title,
    text: String,
    compact: String,
    needle: Needle,
    executable: Option<String>,
}

impl Probe {
    pub(crate) fn new(query: &Query) -> Probe {
        let title = Title::new(&query.title);
        let text = title.text();
        Probe {
            compact: title.compact(),
            needle: Needle::new(&text),
            text,
            title,
            executable: query
                .executable
                .as_deref()
                .map(|path| file_name(path.trim()).to_lowercase())
                .filter(|name| !name.is_empty()),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.text.is_empty() && self.executable.is_none()
    }

    pub(crate) fn judge(&self, entry: &Entry) -> Option<Verdict> {
        let by_title = self.judge_title(entry);
        let executable_hit = self
            .executable
            .as_ref()
            .is_some_and(|name| entry.executable.as_ref() == Some(name));
        let verdict = match (by_title, executable_hit) {
            (Some(title), false) => title,
            (Some(title), true) if matches!(title.reason, Reason::ExactTitle) => title,
            (Some(title), true) if title.score.value() >= WEAKEST => Verdict {
                score: Score(EXECUTABLE_WITH_TITLE),
                reason: Reason::Executable,
                closeness: title.closeness,
            },
            (_, true) => Verdict {
                score: Score(EXECUTABLE_ALONE),
                reason: Reason::Executable,
                closeness: None,
            },
            (None, false) => return None,
        };
        (verdict.score.value() >= WEAKEST).then_some(verdict)
    }

    fn judge_title(&self, entry: &Entry) -> Option<Verdict> {
        if self.text.is_empty() {
            return None;
        }
        if self.text == entry.text {
            return Some(Verdict {
                score: Score(EXACT_TITLE),
                reason: Reason::ExactTitle,
                closeness: None,
            });
        }
        if entry.acronym.as_deref() == Some(self.compact.as_str()) {
            return Some(Verdict {
                score: Score(ACRONYM),
                reason: Reason::Acronym,
                closeness: None,
            });
        }
        let closeness = self.needle.find(&entry.haystack).filter(|closeness| {
            *closeness >= rikka_fuzzy::Score::new(FUZZY_QUALITY * self.title.letters() as f32)
        });
        let words = &self.title.words;
        let matched = words
            .iter()
            .filter(|word| entry.words.iter().any(|candidate| covers(word, candidate)))
            .count();
        if matched == words.len() {
            let ratio = (self.title.letters() as f32 / entry.letters.max(1) as f32).min(1.0);
            return Some(Verdict {
                score: Score(WORDS_BASE + (WORDS_RANGE * ratio).round() as u8),
                reason: Reason::Words,
                closeness,
            });
        }
        let partial = (PARTIAL_BASE + PARTIAL_RANGE * matched as f32 / words.len() as f32) as u8;
        let score = match closeness {
            Some(_) => partial.max(FUZZY),
            None => partial,
        };
        Some(Verdict {
            score: Score(score),
            reason: Reason::Fuzzy,
            closeness,
        })
    }
}

fn covers(word: &str, candidate: &str) -> bool {
    word == candidate || (word.chars().count() >= PREFIX_MIN && candidate.starts_with(word))
}

pub(crate) fn rank(entries: &[Entry], probe: &Probe) -> Vec<(Verdict, usize)> {
    let mut found: Vec<(Verdict, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(at, entry)| probe.judge(entry).map(|verdict| (verdict, at)))
        .collect();
    found.sort_by(|(first, at), (second, other)| {
        second
            .score
            .cmp(&first.score)
            .then_with(|| second.closeness.cmp(&first.closeness))
            .then_with(|| entries[*at].letters.cmp(&entries[*other].letters))
            .then(at.cmp(other))
    });
    found
}
