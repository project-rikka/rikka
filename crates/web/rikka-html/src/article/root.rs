use crate::document::{Child, Document, Element};

use super::elements;
use super::measures::Measures;
use super::survey::Facts;

const LEAST_MAIN_SHARE: u32 = 4;

pub(super) fn find<'a>(
    document: &'a Document<'a>,
    facts: &[Facts],
    kept: &Measures,
) -> Option<Element<'a>> {
    let total = kept.weight(0..document.len());
    let weight = |element: Element<'a>| kept.weight(element.index()..element.end());
    let heaviest = |is_candidate: &dyn Fn(Element<'a>) -> bool, within: Option<Element<'a>>| {
        elements(document)
            .filter(|element| {
                within.is_none_or(|outer| (outer.index()..outer.end()).contains(&element.index()))
            })
            .filter(|element| is_candidate(*element))
            .max_by_key(|element| weight(*element))
    };

    let main = heaviest(
        &|element| element.name() == "main" || facts[element.index()].has(Facts::MAIN_ROLE),
        None,
    )
    .filter(|main| weight(*main) > 0 && weight(*main) >= total / LEAST_MAIN_SHARE);
    let scope = main.map_or(total, weight);
    let article = heaviest(&|element| element.name() == "article", main)
        .filter(|article| weight(*article) > 0 && is_most(weight(*article), scope));
    article.or(main).or_else(|| densest(document, kept, total))
}

fn is_most(part: u32, whole: u32) -> bool {
    u64::from(part) * 5 >= u64::from(whole) * 3
}

fn densest<'a>(document: &'a Document<'a>, kept: &Measures, total: u32) -> Option<Element<'a>> {
    let mut chosen = elements(document).find(|element| element.name() == "body")?;
    let enough = total - total / 10;
    while let Some(inner) = chosen.children().find_map(|child| match child {
        Child::Element(inner) if kept.weight(inner.index()..inner.end()) >= enough => Some(inner),
        Child::Element(_) | Child::Text(_) => None,
    }) {
        chosen = inner;
    }
    is_container(chosen).then_some(chosen)
}

fn is_container(element: Element<'_>) -> bool {
    matches!(
        element.name(),
        "body"
            | "div"
            | "section"
            | "main"
            | "article"
            | "center"
            | "form"
            | "table"
            | "tbody"
            | "td"
            | "tr"
    )
}
