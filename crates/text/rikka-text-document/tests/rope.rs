use std::ops::Range;

use rikka_test_property::{Property, Source, StateMachine};
use rikka_text_document::Rope;

const PIECES: [&str; 9] = [
    "a",
    "é",
    "日本語",
    "\n",
    "word ",
    "🙂",
    "line\nbreak\n",
    "\n\n\n",
    "    indented(text) { }",
];

const CROWDED: usize = 48 * 1024;

const LOOKAHEAD: usize = 40;

pub(crate) fn text(source: &mut Source) -> String {
    match source.below(8) {
        0 => source.pick(&PIECES).repeat(source.int(16..=600)),
        1 | 2 => source.string(0..=24),
        _ => source.pick(&PIECES).to_owned(),
    }
}

pub(crate) fn boundary(text: &str, raw: usize) -> usize {
    text.floor_char_boundary(raw % (text.len() + 1))
}

fn span(text: &str, start: usize, reach: usize) -> Range<usize> {
    let start = boundary(text, start);
    start..text.floor_char_boundary(start + reach)
}

fn line_start(text: &str, line: usize) -> usize {
    match line {
        0 => 0,
        _ => text
            .match_indices('\n')
            .nth(line - 1)
            .map_or(text.len(), |(at, _)| at + 1),
    }
}

#[derive(Debug)]
enum Edit {
    Insert { at: usize, text: String },
    Remove { start: usize, reach: usize },
}

#[derive(Debug)]
struct Operation {
    edit: Edit,
    at: usize,
    reach: usize,
    line: usize,
}

struct Ropes {
    rope: Rope,
    model: String,
}

impl Ropes {
    fn agree_on_extent(&self) {
        assert_eq!(self.rope.len(), self.model.len());
        assert_eq!(self.rope.char_count(), self.model.chars().count());
        assert_eq!(self.rope.line_count(), self.model.matches('\n').count() + 1);
        assert_eq!(self.rope.is_empty(), self.model.is_empty());
        assert!(self.rope == *self.model);
    }

    fn agree_at(&self, at: usize) {
        let model = &self.model;
        let floor = model.floor_char_boundary(at);
        let line = model.as_bytes()[..at.min(model.len())]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count();
        let character = model[..floor].chars().count();
        assert_eq!(self.rope.line_of(at), line);
        assert_eq!(self.rope.line_start(line), line_start(model, line));
        assert_eq!(self.rope.byte_to_char(at), character);
        assert_eq!(self.rope.char_to_byte(character), floor);
        assert_eq!(self.rope.floor_char_boundary(at), floor);
        assert_eq!(
            self.rope.ceil_char_boundary(at),
            model.ceil_char_boundary(at)
        );
        assert_eq!(self.rope.char_at(floor), model[floor..].chars().next());
        assert_eq!(
            self.rope.char_before(floor),
            model[..floor].chars().next_back()
        );
        let (chunk, start) = self.rope.chunk_at(at);
        assert_eq!(chunk.is_empty(), at >= model.len());
        if !chunk.is_empty() {
            assert!(start <= at && at < start + chunk.len());
            assert_eq!(&model[start..start + chunk.len()], chunk);
        }
    }

    fn agree_within(&self, range: Range<usize>) {
        let model = &self.model;
        assert_eq!(self.rope.slice(range.clone()), model[range.clone()]);
        assert_eq!(
            self.rope.chunks(range.clone()).collect::<String>(),
            model[range.clone()]
        );
        let ahead: String = self.rope.chars_from(range.start).take(LOOKAHEAD).collect();
        let behind: String = self.rope.chars_before(range.end).take(LOOKAHEAD).collect();
        assert_eq!(
            ahead,
            model[range.start..]
                .chars()
                .take(LOOKAHEAD)
                .collect::<String>()
        );
        assert_eq!(
            behind,
            model[..range.end]
                .chars()
                .rev()
                .take(LOOKAHEAD)
                .collect::<String>()
        );
    }

    fn agree_on_line(&self, line: usize) {
        let line = line % self.rope.line_count();
        let start = line_start(&self.model, line);
        let end = self.model[start..]
            .find('\n')
            .map_or(self.model.len(), |at| start + at);
        assert_eq!(self.rope.line_span(line), start..end);
    }
}

impl StateMachine for Ropes {
    type Operation = Operation;

    fn operation(&self, source: &mut Source) -> Operation {
        let crowded = self.model.len() > CROWDED;
        let edit = match source.below(10) {
            0..=5 if !crowded => Edit::Insert {
                at: source.int(..=usize::MAX >> 1),
                text: text(source),
            },
            6 => Edit::Remove {
                start: source.int(..=usize::MAX >> 1),
                reach: source.int(..=4096),
            },
            _ => Edit::Remove {
                start: source.int(..=usize::MAX >> 1),
                reach: source.int(..=12),
            },
        };
        Operation {
            edit,
            at: source.int(..=usize::MAX >> 1),
            reach: source.int(..=3000),
            line: source.int(..=1 << 16),
        }
    }

    fn apply(&mut self, operation: &Operation) {
        let kept = (self.rope.clone(), self.model.clone());
        match &operation.edit {
            Edit::Insert { at, text } => {
                let at = boundary(&self.model, *at);
                self.rope.insert(at, text);
                self.model.insert_str(at, text);
            }
            Edit::Remove { start, reach } => {
                let range = span(&self.model, *start, *reach);
                self.rope.remove(range.clone());
                self.model.replace_range(range, "");
            }
        }
        assert!(kept.0 == *kept.1, "a clone changed with its original");
        self.agree_on_extent();
        self.agree_at(operation.at % (self.model.len() + 2));
        self.agree_within(span(&self.model, operation.at, operation.reach));
        self.agree_on_line(operation.line);
    }
}

#[test]
fn edits_and_queries_agree_with_a_string() {
    Property::new()
        .cases(96)
        .steps(1..=96)
        .check_machine(|| Ropes {
            rope: Rope::new(),
            model: String::new(),
        });
}
