use std::ops::Range;

use rikka_text_document::{Rope, Splice};

const WHOLE: usize = 512 * 1024;
const REACH: usize = 128 * 1024;
const MARGIN: usize = 32 * 1024;
const LARGEST: usize = 4 * REACH;

/// The part of a document its tree covers: all of it, or in a long one the lines around the view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Section {
    #[default]
    Whole,
    Part(Range<usize>),
}

impl Section {
    pub(crate) fn around(
        rope: &Rope,
        view: &Range<usize>,
        known: [Option<&Section>; 2],
    ) -> Section {
        if rope.len() <= WHOLE {
            return Section::Whole;
        }
        let start = view.start.min(rope.len());
        let end = view.end.clamp(start, rope.len().min(start + REACH));
        known
            .into_iter()
            .flatten()
            .find(|known| known.serves(rope.len(), start..end))
            .cloned()
            .unwrap_or_else(|| {
                let from = line_near(rope, start.saturating_sub(REACH));
                let to = rope.ceil_char_boundary((end + REACH).min(rope.len()));
                Section::Part(from..to)
            })
    }

    fn serves(&self, len: usize, view: Range<usize>) -> bool {
        let Section::Part(part) = self else {
            return false;
        };
        part.len() <= LARGEST
            && (part.start == 0 || part.start + MARGIN <= view.start)
            && (part.end == len || view.end + MARGIN <= part.end)
    }

    pub(crate) fn covers(&self, at: usize) -> bool {
        match self {
            Section::Whole => true,
            Section::Part(part) => part.start <= at && at <= part.end,
        }
    }

    pub(crate) fn apply_splice(&mut self, splice: &Splice) {
        let Section::Part(part) = self else {
            return;
        };
        let moved = |at: usize, inside: usize| match at {
            at if at >= splice.old_end => at - splice.old_end + splice.new_end,
            at if at > splice.start => inside,
            at => at,
        };
        *part = moved(part.start, splice.start)..moved(part.end, splice.new_end);
    }
}

fn line_near(rope: &Rope, at: usize) -> usize {
    let line = rope.line_start(rope.line_of(at));
    match at - line <= MARGIN {
        true => line,
        false => rope.ceil_char_boundary(at),
    }
}
