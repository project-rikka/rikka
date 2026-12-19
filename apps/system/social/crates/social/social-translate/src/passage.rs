use std::cmp::Reverse;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::ops::Range;

use crate::guess::Guess;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece<M> {
    Text(String),
    Kept { mark: M, text: String },
    Marked { mark: M, pieces: Vec<Piece<M>> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Role<M> {
    Keep(M),
    Style(M),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passage<M> {
    paragraphs: Vec<Vec<Piece<M>>>,
}

impl<M> Passage<M> {
    #[must_use]
    pub fn new(paragraphs: Vec<Vec<Piece<M>>>) -> Passage<M> {
        Passage { paragraphs }
    }

    #[must_use]
    pub fn plain(text: impl Into<String>) -> Passage<M> {
        Passage {
            paragraphs: vec![vec![Piece::Text(text.into())]],
        }
    }

    #[must_use]
    pub fn paragraphs(&self) -> &[Vec<Piece<M>>] {
        &self.paragraphs
    }

    #[must_use]
    pub fn words(&self) -> String {
        let mut words = String::new();
        for (at, paragraph) in self.paragraphs.iter().enumerate() {
            if at > 0 {
                words.push('\n');
            }
            push_words(paragraph, &mut words);
        }
        words
    }

    #[must_use]
    pub fn guess(&self) -> Guess {
        Guess::of_text(&self.words())
    }

    pub(crate) fn has_words(&self) -> bool {
        self.words().chars().any(char::is_alphabetic)
    }
}

impl<M: Hash> Passage<M> {
    #[must_use]
    pub fn digest(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for paragraph in &self.paragraphs {
            hash_pieces(paragraph, &mut hasher);
            hasher.write_u8(0xff);
        }
        hasher.finish()
    }
}

impl<M: Clone + PartialEq> Passage<M> {
    #[must_use]
    pub fn flattened(&self) -> (String, Vec<(Range<usize>, M)>) {
        let mut text = String::new();
        let mut spans = Vec::new();
        for (at, paragraph) in self.paragraphs.iter().enumerate() {
            if at > 0 {
                text.push('\n');
            }
            flatten_into(paragraph, &mut text, &mut spans);
        }
        spans.sort_by_key(|(range, _)| (range.start, Reverse(range.end)));
        (text, joined(spans))
    }
}

impl<M: Clone> Passage<M> {
    #[must_use]
    pub fn from_spans(
        text: &str,
        spans: impl IntoIterator<Item = (Range<usize>, Role<M>)>,
    ) -> Passage<M> {
        Passage {
            paragraphs: vec![pieces_of_spans(text, spans)],
        }
    }
}

fn flatten_into<M: Clone>(
    pieces: &[Piece<M>],
    text: &mut String,
    spans: &mut Vec<(Range<usize>, M)>,
) {
    for piece in pieces {
        let start = text.len();
        match piece {
            Piece::Text(words) => text.push_str(words),
            Piece::Kept { mark, text: kept } => {
                text.push_str(kept);
                spans.push((start..text.len(), mark.clone()));
            }
            Piece::Marked { mark, pieces } => {
                flatten_into(pieces, text, spans);
                if text.len() > start {
                    spans.push((start..text.len(), mark.clone()));
                }
            }
        }
    }
}

fn joined<M: PartialEq>(spans: Vec<(Range<usize>, M)>) -> Vec<(Range<usize>, M)> {
    let mut kept: Vec<(Range<usize>, M)> = Vec::with_capacity(spans.len());
    for (range, mark) in spans {
        match kept
            .iter_mut()
            .find(|(before, known)| before.end == range.start && *known == mark)
        {
            Some((before, _)) => before.end = range.end,
            None => kept.push((range, mark)),
        }
    }
    kept
}

fn push_words<M>(pieces: &[Piece<M>], words: &mut String) {
    for piece in pieces {
        match piece {
            Piece::Text(text) => words.push_str(text),
            Piece::Kept { .. } => words.push(' '),
            Piece::Marked { pieces, .. } => push_words(pieces, words),
        }
    }
}

fn hash_pieces<M: Hash>(pieces: &[Piece<M>], hasher: &mut DefaultHasher) {
    for piece in pieces {
        match piece {
            Piece::Text(text) => {
                hasher.write_u8(0);
                text.hash(hasher);
            }
            Piece::Kept { mark, text } => {
                hasher.write_u8(1);
                mark.hash(hasher);
                text.hash(hasher);
            }
            Piece::Marked { mark, pieces } => {
                hasher.write_u8(2);
                mark.hash(hasher);
                hash_pieces(pieces, hasher);
                hasher.write_u8(3);
            }
        }
    }
}

struct Span<M> {
    range: Range<usize>,
    role: Role<M>,
}

impl<M> Span<M> {
    fn keeps(&self) -> bool {
        matches!(self.role, Role::Keep(_))
    }
}

fn pieces_of_spans<M: Clone>(
    text: &str,
    spans: impl IntoIterator<Item = (Range<usize>, Role<M>)>,
) -> Vec<Piece<M>> {
    let mut spans: Vec<Span<M>> = spans
        .into_iter()
        .filter(|(range, _)| {
            range.start < range.end
                && range.end <= text.len()
                && text.is_char_boundary(range.start)
                && text.is_char_boundary(range.end)
        })
        .map(|(range, role)| Span { range, role })
        .collect();
    spans.sort_by_key(|span| (span.range.start, Reverse(span.range.end), span.keeps()));
    let mut keeps: Vec<Range<usize>> = Vec::new();
    spans.retain(|span| {
        if !span.keeps() {
            return true;
        }
        let overlaps = keeps
            .iter()
            .any(|kept| kept.start < span.range.end && span.range.start < kept.end);
        if !overlaps {
            keeps.push(span.range.clone());
        }
        !overlaps
    });
    for span in spans.iter_mut().filter(|span| !span.keeps()) {
        for kept in &keeps {
            if kept.start < span.range.start && span.range.start < kept.end {
                span.range.start = kept.start;
            }
            if kept.start < span.range.end && span.range.end < kept.end {
                span.range.end = kept.end;
            }
        }
    }
    spans.sort_by_key(|span| (span.range.start, Reverse(span.range.end), span.keeps()));

    let mut bounds: Vec<usize> = spans
        .iter()
        .flat_map(|span| [span.range.start, span.range.end])
        .chain([0, text.len()])
        .collect();
    bounds.sort_unstable();
    bounds.dedup();
    let segments: Vec<Segment> = bounds
        .windows(2)
        .map(|pair| Segment {
            range: pair[0]..pair[1],
            active: spans
                .iter()
                .enumerate()
                .filter(|(_, span)| span.range.start <= pair[0] && pair[1] <= span.range.end)
                .map(|(index, _)| index)
                .collect(),
        })
        .collect();
    group(text, &spans, &segments, 0)
}

struct Segment {
    range: Range<usize>,
    active: Vec<usize>,
}

fn group<M: Clone>(
    text: &str,
    spans: &[Span<M>],
    segments: &[Segment],
    depth: usize,
) -> Vec<Piece<M>> {
    let mut pieces: Vec<Piece<M>> = Vec::new();
    let mut at = 0;
    while at < segments.len() {
        let outer = segments[at].active.get(depth).copied();
        let mut end = at + 1;
        while end < segments.len() && segments[end].active.get(depth).copied() == outer {
            end += 1;
        }
        let run = &segments[at..end];
        let start = run[0].range.start;
        let stop = run[run.len() - 1].range.end;
        match outer {
            None => match pieces.last_mut() {
                Some(Piece::Text(before)) => before.push_str(&text[start..stop]),
                _ => pieces.push(Piece::Text(text[start..stop].to_owned())),
            },
            Some(index) => pieces.push(match &spans[index].role {
                Role::Keep(mark) => Piece::Kept {
                    mark: mark.clone(),
                    text: text[start..stop].to_owned(),
                },
                Role::Style(mark) => Piece::Marked {
                    mark: mark.clone(),
                    pieces: group(text, spans, run, depth + 1),
                },
            }),
        }
        at = end;
    }
    pieces
}
