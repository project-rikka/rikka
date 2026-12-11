use std::iter::FusedIterator;
use std::ops::Range;

use crate::analysis::{Analyzed, Characters};
use crate::mirroring::paired_bracket;
use crate::properties::BracketType;
use crate::script::script_extensions;
use crate::tables::enums::Script;

const BRACKET_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ScriptRun {
    pub range: Range<usize>,
    pub script: Script,
}

#[derive(Clone, Copy, Debug)]
struct OpenBracket {
    closing: char,
    script: Script,
}

#[derive(Clone, Debug)]
struct Brackets {
    open: [OpenBracket; BRACKET_DEPTH],
    depth: usize,
    unresolved: usize,
    carried: Option<Script>,
}

#[derive(Clone, Debug)]
pub struct ScriptRuns<'a> {
    characters: Analyzed<'a>,
    brackets: Brackets,
}

impl<'a> ScriptRuns<'a> {
    pub(crate) fn new(characters: Analyzed<'a>) -> Self {
        ScriptRuns {
            characters,
            brackets: Brackets {
                open: [OpenBracket {
                    closing: '\0',
                    script: Script::Common,
                }; BRACKET_DEPTH],
                depth: 0,
                unresolved: 0,
                carried: None,
            },
        }
    }
}

impl Brackets {
    fn open(&mut self, closing: char, script: Script) {
        if self.depth == BRACKET_DEPTH {
            self.open.copy_within(1.., 0);
            self.depth -= 1;
            self.unresolved = self.unresolved.min(self.depth);
        }
        self.open[self.depth] = OpenBracket { closing, script };
        self.depth += 1;
        if script == Script::Common {
            self.unresolved += 1;
        }
    }

    fn close(&mut self, closing: char) -> Option<Script> {
        let found = self.open[..self.depth]
            .iter()
            .rposition(|bracket| bracket.closing == closing)?;
        let script = self.open[found].script;
        self.depth = found;
        self.unresolved = self.unresolved.min(self.depth);
        Some(script)
    }

    fn resolve(&mut self, script: Script) {
        let start = self.depth - self.unresolved;
        for bracket in &mut self.open[start..self.depth] {
            bracket.script = script;
        }
        self.unresolved = 0;
    }

    fn next_run(&mut self, characters: &mut Analyzed<'_>) -> Option<ScriptRun> {
        let start = characters.offset();
        let end = characters.end();
        if start >= end {
            return None;
        }
        let mut current = match self.carried.take() {
            Some(script) => {
                characters.skip();
                script
            }
            None => Script::Common,
        };
        while let Some(analyzed) = characters.peek() {
            let character = analyzed.value;
            let properties = analyzed.properties;
            let mut script = properties.script();
            if matches!(script, Script::Common | Script::Inherited) {
                match properties.bracket_type() {
                    Some(BracketType::Open) => {
                        if let Some(bracket) = paired_bracket(character) {
                            self.open(bracket.pair, current);
                        }
                    }
                    Some(BracketType::Close) => {
                        if let Some(opening) = self.close(character) {
                            script = opening;
                        }
                    }
                    None => {}
                }
            }
            let continues = matches!(script, Script::Common | Script::Inherited)
                || script == current
                || current == Script::Common
                || properties.has_script_extensions()
                    && script_extensions(character).contains(&current);
            if !continues {
                self.carried = Some(script);
                return Some(ScriptRun {
                    range: start..analyzed.offset as usize,
                    script: current,
                });
            }
            if current == Script::Common && !matches!(script, Script::Common | Script::Inherited) {
                current = script;
                self.resolve(script);
            }
            characters.skip();
        }
        Some(ScriptRun {
            range: start..end,
            script: current,
        })
    }
}

impl Iterator for ScriptRuns<'_> {
    type Item = ScriptRun;

    fn next(&mut self) -> Option<ScriptRun> {
        self.brackets.next_run(&mut self.characters)
    }
}

impl FusedIterator for ScriptRuns<'_> {}
