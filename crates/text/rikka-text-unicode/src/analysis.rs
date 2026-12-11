use std::ops::Range;
use std::str::CharIndices;

use crate::properties::{Properties, properties};
use crate::script_runs::ScriptRuns;
use crate::segmentation::Graphemes;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Character {
    pub offset: u32,
    pub value: char,
    pub properties: Properties,
}

#[derive(Clone, Debug, Default)]
pub struct TextAnalysis {
    characters: Vec<Character>,
    text_len: usize,
}

impl TextAnalysis {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn analyze(&mut self, text: &str) {
        self.characters.clear();
        self.characters
            .extend(text.char_indices().map(|(offset, value)| Character {
                offset: offset as u32,
                value,
                properties: properties(value),
            }));
        self.text_len = text.len();
    }

    #[inline]
    pub fn characters(&self) -> &[Character] {
        &self.characters
    }

    #[inline]
    pub fn text_len(&self) -> usize {
        self.text_len
    }

    pub fn index_of(&self, offset: usize) -> usize {
        self.characters
            .partition_point(|character| (character.offset as usize) < offset)
    }

    pub fn within(&self, range: Range<usize>) -> &[Character] {
        &self.characters[self.index_of(range.start)..self.index_of(range.end)]
    }

    pub fn script_runs(&self) -> ScriptRuns<'_> {
        ScriptRuns::new(self.cursor())
    }

    pub fn graphemes<'a>(&'a self, text: &'a str, range: Range<usize>) -> Graphemes<'a> {
        Graphemes::new(
            text,
            Source::Analyzed(Analyzed::new(self.within(range.clone()), range.end)),
        )
    }

    pub(crate) fn cursor(&self) -> Analyzed<'_> {
        Analyzed::new(&self.characters, self.text_len)
    }
}

pub(crate) trait Characters: Clone {
    fn peek(&self) -> Option<Character>;

    fn skip(&mut self);

    fn offset(&self) -> usize;

    fn end(&self) -> usize;

    #[inline]
    fn next_character(&mut self) -> Option<Character> {
        let character = self.peek()?;
        self.skip();
        Some(character)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Decoding<'a> {
    characters: CharIndices<'a>,
    end: usize,
}

impl<'a> Decoding<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self {
            characters: text.char_indices(),
            end: text.len(),
        }
    }
}

#[inline]
fn analyzed((offset, value): (usize, char)) -> Character {
    Character {
        offset: offset as u32,
        value,
        properties: properties(value),
    }
}

impl Characters for Decoding<'_> {
    #[inline]
    fn peek(&self) -> Option<Character> {
        self.characters.clone().next().map(analyzed)
    }

    #[inline]
    fn skip(&mut self) {
        self.characters.next();
    }

    #[inline]
    fn next_character(&mut self) -> Option<Character> {
        self.characters.next().map(analyzed)
    }

    #[inline]
    fn offset(&self) -> usize {
        self.characters.offset()
    }

    #[inline]
    fn end(&self) -> usize {
        self.end
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Analyzed<'a> {
    characters: &'a [Character],
    end: usize,
}

impl<'a> Analyzed<'a> {
    fn new(characters: &'a [Character], end: usize) -> Self {
        Self { characters, end }
    }
}

impl Characters for Analyzed<'_> {
    #[inline]
    fn peek(&self) -> Option<Character> {
        self.characters.first().copied()
    }

    #[inline]
    fn skip(&mut self) {
        self.characters = self.characters.get(1..).unwrap_or_default();
    }

    #[inline]
    fn offset(&self) -> usize {
        self.characters
            .first()
            .map_or(self.end, |first| first.offset as usize)
    }

    #[inline]
    fn end(&self) -> usize {
        self.end
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Source<'a> {
    Text(Decoding<'a>),
    Analyzed(Analyzed<'a>),
}
