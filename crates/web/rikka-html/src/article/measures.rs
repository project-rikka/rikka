use std::ops::Range;

use crate::document::{Child, Document};

use super::survey::Facts;

const LINKED_SHARE: u32 = 4;
const FEWEST_ENTRIES: u32 = 3;

#[derive(Clone, Copy, Debug, Default)]
struct Totals {
    text: u32,
    linked: u32,
    links: u32,
    jumps: u32,
    translations: u32,
}

pub(super) fn lengths(document: &Document<'_>, facts: &[Facts]) -> Vec<u32> {
    let mut lengths = vec![0; document.len()];
    let mut index = 0;
    while index < document.len() {
        match document.node(index) {
            Some(Child::Text(text)) => lengths[index] = printed(text),
            Some(Child::Element(element)) if facts[index].has(Facts::HIDDEN) => {
                index = element.end();
                continue;
            }
            Some(Child::Element(_)) | None => {}
        }
        index += 1;
    }
    lengths
}

#[derive(Debug)]
pub(super) struct Measures {
    before: Vec<Totals>,
}

impl Measures {
    pub(super) fn of(
        document: &Document<'_>,
        facts: &[Facts],
        lengths: &[u32],
        omitted: &[bool],
    ) -> Measures {
        let mut before = Vec::with_capacity(document.len() + 1);
        let mut totals = Totals::default();
        let mut link_end = 0;
        while before.len() < document.len() {
            let index = before.len();
            before.push(totals);
            match document.node(index) {
                Some(Child::Text(_)) => {
                    let length = lengths[index];
                    totals.text += length;
                    if index < link_end {
                        totals.linked += length;
                    }
                }
                Some(Child::Element(element)) => {
                    let facts = facts[index];
                    if omitted[index] || facts.has(Facts::HIDDEN) {
                        before.resize(element.end(), totals);
                    } else if facts.has(Facts::LINK) {
                        link_end = link_end.max(element.end());
                        totals.links += 1;
                        totals.jumps += u32::from(facts.has(Facts::JUMP));
                        totals.translations += u32::from(facts.has(Facts::TRANSLATION));
                    }
                }
                None => {}
            }
        }
        before.push(totals);
        Measures { before }
    }

    pub(super) fn weight(&self, range: Range<usize>) -> u32 {
        let totals = self.totals(range);
        totals.text - totals.linked + totals.linked / LINKED_SHARE
    }

    pub(super) fn text(&self, range: Range<usize>) -> u32 {
        self.totals(range).text
    }

    pub(super) fn is_mostly_links(&self, range: Range<usize>) -> bool {
        let totals = self.totals(range);
        totals.links > 0 && totals.linked * 2 > totals.text
    }

    pub(super) fn is_index_of_itself(&self, range: Range<usize>) -> bool {
        let totals = self.totals(range);
        totals.links >= FEWEST_ENTRIES
            && (totals.jumps == totals.links || totals.translations == totals.links)
            && u64::from(totals.linked) * 5 > u64::from(totals.text) * 4
    }

    fn totals(&self, range: Range<usize>) -> Totals {
        let (from, to) = (self.before[range.start], self.before[range.end]);
        Totals {
            text: to.text - from.text,
            linked: to.linked - from.linked,
            links: to.links - from.links,
            jumps: to.jumps - from.jumps,
            translations: to.translations - from.translations,
        }
    }
}

fn printed(text: &str) -> u32 {
    let printed = text.bytes().filter(|byte| *byte > b' ').count();
    u32::try_from(printed).unwrap_or(u32::MAX)
}
