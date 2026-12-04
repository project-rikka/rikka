use rikka_test_property::{Property, Source, StateMachine};
use rikka_text_document::{Content, LineEnding, place_of};

use crate::rope::{boundary, text};

const DEPTH: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Typing,
    Other,
}

#[derive(Clone, Debug)]
enum Operation {
    Replace {
        start: usize,
        end: usize,
        text: String,
    },
    Type {
        at: usize,
        typed: char,
    },
    Undo,
    Redo,
    UndoAll,
    RedoAll,
    Interrupt,
}

#[derive(Default)]
struct History {
    text: String,
    past: Vec<String>,
    future: Vec<String>,
    last: Option<Kind>,
}

impl History {
    fn record(&mut self, kind: Kind) {
        if self.last != Some(kind) || kind == Kind::Other {
            if self.past.len() == DEPTH {
                self.past.remove(0);
            }
            self.past.push(self.text.clone());
        }
        self.last = Some(kind);
        self.future.clear();
    }

    fn put(&mut self, start: usize, end: usize, text: &str, kind: Kind) -> bool {
        let text = LineEnding::normalize(text);
        let start = self.text.floor_char_boundary(start);
        let end = self.text.floor_char_boundary(end).max(start);
        if start == end && text.is_empty() {
            return false;
        }
        self.record(kind);
        self.text.replace_range(start..end, &text);
        true
    }

    fn undo(&mut self) -> bool {
        let Some(previous) = self.past.pop() else {
            return false;
        };
        self.future
            .push(std::mem::replace(&mut self.text, previous));
        self.last = None;
        true
    }

    fn redo(&mut self) -> bool {
        let Some(next) = self.future.pop() else {
            return false;
        };
        self.past.push(std::mem::replace(&mut self.text, next));
        self.last = None;
        true
    }
}

struct Document {
    content: Content,
    model: History,
}

impl Document {
    fn undo_all(&mut self) -> bool {
        let mut any = false;
        while self.content.can_undo() {
            assert!(self.content.undo());
            assert!(self.model.undo());
            any = true;
        }
        any
    }

    fn redo_all(&mut self) -> bool {
        let mut any = false;
        while self.content.can_redo() {
            assert!(self.content.redo());
            assert!(self.model.redo());
            any = true;
        }
        any
    }
}

impl StateMachine for Document {
    type Operation = Operation;

    fn operation(&self, source: &mut Source) -> Operation {
        let len = self.model.text.len();
        match source.below(12) {
            0..=4 => {
                let start = boundary(&self.model.text, source.int(..=len));
                Operation::Replace {
                    start,
                    end: start + source.int(..=len - start),
                    text: text(source),
                }
            }
            5..=7 => Operation::Type {
                at: source.int(..=len),
                typed: source.char(),
            },
            8 => Operation::Undo,
            9 => Operation::Redo,
            10 => source.pick(&[Operation::UndoAll, Operation::RedoAll, Operation::Interrupt]),
            _ => Operation::Interrupt,
        }
    }

    fn apply(&mut self, operation: &Operation) {
        let before = self.content.rope().clone();
        let revision = self.content.revision();
        let changed = match operation {
            Operation::Replace { start, end, text } => {
                let changed = self.content.replace(*start..*end, text);
                assert_eq!(changed, self.model.put(*start, *end, text, Kind::Other));
                changed
            }
            Operation::Type { at, typed } => {
                self.content.place_caret(*at, false);
                let kind = match typed {
                    '\n' => Kind::Other,
                    _ => Kind::Typing,
                };
                let typed = typed.to_string();
                assert!(self.content.insert_str(&typed));
                assert!(self.model.put(*at, *at, &typed, kind));
                true
            }
            Operation::Undo => {
                let undone = self.content.undo();
                assert_eq!(undone, self.model.undo());
                undone
            }
            Operation::Redo => {
                let redone = self.content.redo();
                assert_eq!(redone, self.model.redo());
                redone
            }
            Operation::UndoAll => self.undo_all(),
            Operation::RedoAll => self.redo_all(),
            Operation::Interrupt => {
                self.content.interrupt();
                self.model.last = None;
                false
            }
        };
        let now = self.content.text();
        assert_eq!(now, self.model.text);
        assert_eq!(self.content.can_undo(), !self.model.past.is_empty());
        assert_eq!(self.content.can_redo(), !self.model.future.is_empty());
        assert_eq!(changed, self.content.revision() != revision);
        let splices: Vec<_> = self
            .content
            .changes_since(revision)
            .expect("recent changes are remembered")
            .collect();
        if matches!(operation, Operation::UndoAll | Operation::RedoAll) {
            return;
        }
        assert!(splices.len() <= usize::from(changed));
        if let Some(splice) = splices.first() {
            let mut mirror = before.to_string();
            mirror.replace_range(
                splice.start..splice.old_end,
                &now[splice.start..splice.new_end],
            );
            assert_eq!(mirror, now, "{splice:?}");
            assert_eq!(splice.start_place, place_of(&before, splice.start));
            assert_eq!(splice.old_end_place, place_of(&before, splice.old_end));
            assert_eq!(
                splice.new_end_place,
                place_of(self.content.rope(), splice.new_end)
            );
        }
    }
}

#[test]
fn edits_undo_and_splices_agree_with_a_history_of_strings() {
    Property::new().steps(1..=64).check_machine(|| Document {
        content: Content::new(""),
        model: History::default(),
    });
}
