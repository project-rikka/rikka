use std::iter::FusedIterator;
use std::ops::Range;

use crate::analysis::{Characters, Decoding, Source};
use crate::properties::Properties;
use crate::tables::enums::{GraphemeClusterBreak, IndicConjunctBreak};

const CLASS_COUNT: usize = 16;

static KEEP_TOGETHER: [u16; CLASS_COUNT] = keep_together();

const fn bit(class: GraphemeClusterBreak) -> u16 {
    1 << class as u16
}

const fn keep_together() -> [u16; CLASS_COUNT] {
    use GraphemeClusterBreak as G;
    let extending = bit(G::Extend) | bit(G::Zwj) | bit(G::SpacingMark);
    let mut table = [extending; CLASS_COUNT];
    table[G::Cr as usize] = bit(G::Lf);
    table[G::Lf as usize] = 0;
    table[G::Control as usize] = 0;
    table[G::Prepend as usize] = !(bit(G::Cr) | bit(G::Lf) | bit(G::Control));
    table[G::L as usize] = extending | bit(G::L) | bit(G::V) | bit(G::Lv) | bit(G::Lvt);
    table[G::Lv as usize] = extending | bit(G::V) | bit(G::T);
    table[G::V as usize] = extending | bit(G::V) | bit(G::T);
    table[G::Lvt as usize] = extending | bit(G::T);
    table[G::T as usize] = extending | bit(G::T);
    table
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Pictographic {
    #[default]
    None,
    Extended,
    Joined,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Conjunct {
    #[default]
    None,
    Consonant,
    Linked,
}

#[derive(Clone, Copy, Debug, Default)]
struct ClusterState {
    odd_regional_indicators: bool,
    pictographic: Pictographic,
    conjunct: Conjunct,
}

impl ClusterState {
    #[inline]
    fn advance(&mut self, properties: Properties, class: GraphemeClusterBreak) {
        self.odd_regional_indicators =
            class == GraphemeClusterBreak::RegionalIndicator && !self.odd_regional_indicators;
        self.pictographic = if properties.is_extended_pictographic() {
            Pictographic::Extended
        } else if self.pictographic == Pictographic::Extended {
            match class {
                GraphemeClusterBreak::Extend => Pictographic::Extended,
                GraphemeClusterBreak::Zwj => Pictographic::Joined,
                _ => Pictographic::None,
            }
        } else {
            Pictographic::None
        };
        self.conjunct = match (properties.indic_conjunct_break(), self.conjunct) {
            (IndicConjunctBreak::Consonant, _) => Conjunct::Consonant,
            (_, Conjunct::None) => Conjunct::None,
            (IndicConjunctBreak::Linker, _) => Conjunct::Linked,
            (IndicConjunctBreak::Extend, state) => state,
            (IndicConjunctBreak::None, _) => Conjunct::None,
        };
    }

    #[inline]
    fn joins(
        &self,
        previous: GraphemeClusterBreak,
        next: GraphemeClusterBreak,
        properties: Properties,
    ) -> bool {
        if KEEP_TOGETHER[previous as usize] & bit(next) != 0 {
            return true;
        }
        match next {
            GraphemeClusterBreak::RegionalIndicator => self.odd_regional_indicators,
            _ if properties.is_extended_pictographic() => self.pictographic == Pictographic::Joined,
            _ => {
                self.conjunct == Conjunct::Linked
                    && properties.indic_conjunct_break() == IndicConjunctBreak::Consonant
            }
        }
    }
}

fn cluster_end(cursor: &mut impl Characters) -> usize {
    let Some(first) = cursor.next_character() else {
        return cursor.offset();
    };
    let mut previous = first.properties.grapheme_cluster_break();
    let mut state = ClusterState::default();
    state.advance(first.properties, previous);
    while let Some(character) = cursor.peek() {
        let properties = character.properties;
        let class = properties.grapheme_cluster_break();
        if !state.joins(previous, class, properties) {
            return character.offset as usize;
        }
        cursor.skip();
        state.advance(properties, class);
        previous = class;
    }
    cursor.end()
}

#[derive(Clone, Debug)]
pub struct Graphemes<'a> {
    text: &'a str,
    source: Source<'a>,
}

pub fn graphemes(text: &str) -> Graphemes<'_> {
    Graphemes::new(text, Source::Text(Decoding::new(text)))
}

impl<'a> Graphemes<'a> {
    pub(crate) fn new(text: &'a str, source: Source<'a>) -> Self {
        Self { text, source }
    }
}

fn next_cluster(characters: &mut impl Characters) -> Option<Range<usize>> {
    let start = characters.offset();
    if start >= characters.end() {
        return None;
    }
    Some(start..cluster_end(characters))
}

impl<'a> Iterator for Graphemes<'a> {
    type Item = (usize, &'a str);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let cluster = match &mut self.source {
            Source::Text(characters) => next_cluster(characters),
            Source::Analyzed(characters) => next_cluster(characters),
        }?;
        Some((cluster.start, &self.text[cluster]))
    }
}

impl FusedIterator for Graphemes<'_> {}
