use std::ops::Range;

use crate::document::{Child, Document, Element};
use crate::traits::Traits;

use super::measures::Measures;
use super::survey::Facts;

const SHORTEST_FORM: u32 = 400;
const LONGEST_MARK: usize = 4;
const MARK_LABELS: [&str; 4] = ["Link to", "Permalink", "Direct link", "Anchor"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Strictness {
    Full,
    Structure,
}

#[derive(Clone, Debug, Default)]
struct Around {
    content: usize,
    quote: usize,
    heading: Range<usize>,
}

struct Judge<'a> {
    facts: &'a [Facts],
    visible: &'a Measures,
    strictness: Strictness,
    total: u32,
    titles: Vec<usize>,
}

pub(super) fn omitted(
    document: &Document<'_>,
    facts: &[Facts],
    visible: &Measures,
    strictness: Strictness,
) -> Vec<bool> {
    let judge = Judge {
        facts,
        visible,
        strictness,
        total: visible.weight(0..document.len()),
        titles: super::elements(document)
            .filter(|element| element.name() == "h1")
            .map(Element::index)
            .collect(),
    };
    let mut omitted = vec![false; document.len()];
    let mut around = Around::default();
    let mut index = 1;
    while index < document.len() {
        let Some(Child::Element(element)) = document.node(index) else {
            index += 1;
            continue;
        };
        let end = element.end();
        if facts[index].has(Facts::HIDDEN) || judge.is_noise(element, &around) {
            omitted[index] = true;
            index = end;
            continue;
        }
        match element.name() {
            "main" | "article" => around.content = around.content.max(end),
            "blockquote" | "figure" => around.quote = around.quote.max(end),
            "summary" => around.heading = index..end,
            _ if element.traits().has(Traits::HEADING) => around.heading = index..end,
            _ => {}
        }
        index += 1;
    }
    omitted
}

impl Judge<'_> {
    fn is_noise(&self, element: Element<'_>, around: &Around) -> bool {
        let name = element.name();
        if matches!(name, "html" | "body" | "main" | "article" | "math") {
            return false;
        }
        let range = element.index()..element.end();
        let facts = self.facts[range.start];
        if facts.has(Facts::FRAGMENT) && is_mark(element) {
            return true;
        }
        let noisy = self.is_structural(element, name, facts, around)
            || (self.strictness == Strictness::Full && self.is_labelled(name, facts, &range));
        noisy && self.visible.weight(range) <= self.total / 2
    }

    fn is_structural(
        &self,
        element: Element<'_>,
        name: &str,
        facts: Facts,
        around: &Around,
    ) -> bool {
        let range = element.index()..element.end();
        match name {
            "nav" | "dialog" | "menu" => true,
            "footer" => range.start >= around.quote,
            "header" => range.start >= around.content && !self.holds_title(&range),
            "button" => {
                !around.heading.contains(&range.start)
                    || self.visible.text(range) * 5 < self.visible.text(around.heading.clone()) * 4
            }
            "aside" => self.visible.is_mostly_links(range),
            "form" => self.visible.text(range) < SHORTEST_FORM && has_field(element),
            "sup" => element
                .text()
                .next()
                .is_some_and(|text| text.trim_start().starts_with('[')),
            _ => facts.has(Facts::NOISY_ROLE) || facts.has(Facts::MUTED),
        }
    }

    fn is_labelled(&self, name: &str, facts: Facts, range: &Range<usize>) -> bool {
        (facts.has(Facts::LABELLED) && !self.holds_title(range))
            || (matches!(name, "ul" | "ol" | "div" | "aside" | "section" | "details")
                && self.visible.is_index_of_itself(range.clone()))
    }

    fn holds_title(&self, range: &Range<usize>) -> bool {
        let next = self.titles.partition_point(|title| *title < range.start);
        self.titles
            .get(next)
            .is_some_and(|title| *title < range.end)
    }
}

fn is_mark(link: Element<'_>) -> bool {
    let text: String = link.text().collect();
    let text = text.trim();
    (text.len() <= LONGEST_MARK && !text.is_empty() && !text.chars().any(char::is_alphanumeric))
        || MARK_LABELS.iter().any(|label| text.starts_with(label))
}

fn has_field(form: Element<'_>) -> bool {
    form.descendants()
        .any(|element| matches!(element.name(), "input" | "select" | "textarea"))
}
