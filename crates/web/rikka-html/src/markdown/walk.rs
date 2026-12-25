use std::rc::Rc;

use crate::document::{Child, Document, Element};
use crate::traits::Traits;

use super::block::{Block, Code, LAST_NUMBER, List};
use super::phrasing::{Gathering, Style};
use super::reading::{Link, Reading};
use super::{formula, table};

const LINK_SCHEMES: [&str; 3] = ["http://", "https://", "mailto:"];

const MATH: &str = "math";
const LANGUAGE_PREFIXES: [&str; 3] = ["language-", "lang-", "highlight-source-"];
const SHORTEST_ALT: usize = 4;
const LONGEST_PICTURE: usize = 200;

#[derive(Debug, Default)]
pub(super) struct Flow {
    blocks: Vec<Block>,
    gathering: Gathering,
}

impl Flow {
    pub(super) fn paragraph_break(&mut self) {
        if let Some(phrasing) = self.gathering.finish() {
            self.blocks.push(Block::Paragraph(phrasing));
        }
    }

    pub(super) fn push(&mut self, block: Block) {
        self.paragraph_break();
        if matches!(block, Block::Rule) && matches!(self.blocks.last(), None | Some(Block::Rule)) {
            return;
        }
        self.blocks.push(block);
    }

    pub(super) fn finish(mut self) -> Vec<Block> {
        self.paragraph_break();
        if matches!(self.blocks.last(), Some(Block::Rule)) {
            self.blocks.pop();
        }
        self.blocks
    }
}

pub(crate) fn is_skipped(element: Element<'_>) -> bool {
    element.traits().has(Traits::SKIPPED) && element.name() != MATH
}

pub(super) fn blocks(document: &Document<'_>, reading: Reading<'_>) -> Vec<Block> {
    let mut flow = Flow::default();
    for child in document.children() {
        node(child, &Style::default(), &mut flow, reading);
    }
    flow.finish()
}

pub(super) fn node(child: Child<'_>, style: &Style, flow: &mut Flow, reading: Reading<'_>) {
    match child {
        Child::Text(text) => flow.gathering.text(text, style),
        Child::Element(element) => self::element(element, style, flow, reading),
    }
}

pub(super) fn contents(element: Element<'_>, style: &Style, reading: Reading<'_>) -> Vec<Block> {
    let mut flow = Flow::default();
    self::element(element, style, &mut flow, reading);
    flow.finish()
}

fn element(element: Element<'_>, style: &Style, flow: &mut Flow, reading: Reading<'_>) {
    let name = element.name();
    let traits = element.traits();
    if name == MATH && reading.is_article() {
        if let Some(tex) = formula::tex(element) {
            flow.gathering.text(&tex, style);
        }
        return;
    }
    if traits.has(Traits::SKIPPED) || reading.hides(element) {
        return;
    }
    let style = &reading.styled(element, marked(element, style, reading));
    if reading.is_deepest() {
        for child in visible(element, reading) {
            match child {
                Child::Text(text) => flow.gathering.text(text, style),
                Child::Element(inner) if inner.name() == "br" => flow.gathering.line_break(),
                Child::Element(_) => {}
            }
        }
        return;
    }
    let reading = reading.deeper(1);
    match name {
        "br" => flow.gathering.line_break(),
        "img" => image(element, style, flow, reading),
        "a" if reading.is_article() => anchor(element, style, flow, reading),
        "sup" | "sub" if reading.is_article() => {
            flow.gathering
                .text(if name == "sup" { "^" } else { "_" }, style);
            children(element, style, flow, reading);
        }
        "hr" => flow.push(Block::Rule),
        "pre" | "xmp" | "listing" | "plaintext" => {
            if let Some(code) = preformatted(element, reading) {
                flow.push(Block::Code(code));
            }
        }
        _ if traits.has(Traits::HEADING) => {
            let level = usize::from(name.as_bytes()[1] - b'0');
            let mut inner = Flow::default();
            children(element, style, &mut inner, reading);
            for block in inner.finish() {
                flow.push(match block {
                    Block::Paragraph(phrasing) => Block::Heading(
                        level,
                        match reading.is_article() {
                            true => phrasing.with_whole_links_only(),
                            false => phrasing,
                        },
                    ),
                    other => other,
                });
            }
        }
        "blockquote" if reading.may_nest() => {
            let mut inner = Flow::default();
            children(element, style, &mut inner, reading.nested());
            let blocks = inner.finish();
            if !blocks.is_empty() {
                flow.push(Block::Quote(blocks));
            }
        }
        "ul" | "ol" | "menu" | "dir" if reading.may_nest() => {
            list(element, style, flow, reading.nested());
        }
        "table" => table::table(element, style, flow, reading),
        _ if traits.has(Traits::BLOCK) => {
            flow.paragraph_break();
            children(element, style, flow, reading);
            flow.paragraph_break();
        }
        _ => children(element, style, flow, reading),
    }
}

fn children(element: Element<'_>, style: &Style, flow: &mut Flow, reading: Reading<'_>) {
    for child in element.children() {
        node(child, style, flow, reading);
    }
}

fn marked(element: Element<'_>, style: &Style, reading: Reading<'_>) -> Style {
    let mut marked = style.clone();
    match element.name() {
        "b" | "strong" | "dt" => marked.strong = true,
        "cite" | "dfn" | "var" if reading.is_article() => {}
        "i" | "em" | "cite" | "dfn" | "var" => marked.emphasis = true,
        "s" | "strike" | "del" => marked.strike = true,
        "code" | "kbd" | "samp" | "tt" => marked.code = true,
        "a" if !reading.is_article() => {
            if let Some(target) = element
                .attribute("href")
                .and_then(|href| link_target(&href))
            {
                marked.link = Some(target);
            }
        }
        _ => {}
    }
    marked
}

fn anchor(element: Element<'_>, style: &Style, flow: &mut Flow, reading: Reading<'_>) {
    let target = reading
        .cleaned()
        .zip(element.attribute("href"))
        .and_then(|(cleaned, href)| cleaned.links.target(&href));
    let reading = reading.linked(element);
    let holds_blocks = element.descendants().any(|inner| {
        let traits = inner.traits();
        traits.has(Traits::BLOCK) || traits.has(Traits::HEADING)
    });
    if !holds_blocks {
        flow.gathering.separate_links();
        let linked = Style {
            link: target,
            ..style.clone()
        };
        children(element, &linked, flow, reading);
        return;
    }

    let mut inner = Flow::default();
    children(element, style, &mut inner, reading);
    let mut blocks = inner.finish();
    if let Some(target) = target {
        let title = blocks
            .iter()
            .position(|block| matches!(block, Block::Heading(..)))
            .or_else(|| {
                blocks
                    .iter()
                    .position(|block| matches!(block, Block::Paragraph(_)))
            });
        if let Some(Block::Heading(_, phrasing) | Block::Paragraph(phrasing)) =
            title.and_then(|at| blocks.get_mut(at))
        {
            phrasing.link_to(&target);
        }
    }
    for block in blocks {
        flow.push(block);
    }
}

fn image(element: Element<'_>, style: &Style, flow: &mut Flow, reading: Reading<'_>) {
    let Some(alt) = element.attribute("alt") else {
        return;
    };
    let Some(cleaned) = reading.cleaned() else {
        if style.link.is_some() {
            flow.gathering.text(&alt, style);
        }
        return;
    };
    match reading.link() {
        Link::Wordless => flow.gathering.text(&alt, style),
        Link::Worded => {}
        Link::Absent if alt.trim().len() >= SHORTEST_ALT => {
            let source = element
                .attribute("src")
                .and_then(|source| cleaned.links.target(&source))
                .filter(|source| source.len() <= LONGEST_PICTURE);
            let shown = match source {
                Some(source) => format!("![{alt}]({source})"),
                None => format!("![{alt}]"),
            };
            flow.gathering.text(&shown, style);
        }
        Link::Absent => {}
    }
}

fn link_target(href: &str) -> Option<Rc<str>> {
    let target: String = href
        .trim_matches(|character: char| character.is_ascii_whitespace())
        .chars()
        .filter(|character| !matches!(character, '\t' | '\n' | '\r'))
        .collect();
    let lowered = target.to_ascii_lowercase();
    LINK_SCHEMES
        .iter()
        .any(|scheme| lowered.len() > scheme.len() && lowered.starts_with(scheme))
        .then(|| Rc::from(target))
}

fn list(element: Element<'_>, style: &Style, flow: &mut Flow, reading: Reading<'_>) {
    let start = match element.name() {
        "ol" => Some(
            element
                .attribute("start")
                .and_then(|start| start.trim().parse::<u64>().ok())
                .unwrap_or(1)
                .min(LAST_NUMBER),
        ),
        _ => None,
    };
    let mut items = Vec::new();
    let mut item: Option<Flow> = None;
    for child in element.children() {
        match child {
            Child::Element(entry) if entry.name() == "li" => {
                if let Some(done) = item.take() {
                    items.push(done.finish());
                }
                let mut fresh = Flow::default();
                self::element(entry, style, &mut fresh, reading);
                item = Some(fresh);
            }
            other => node(
                other,
                style,
                item.get_or_insert_with(Flow::default),
                reading,
            ),
        }
    }
    if let Some(done) = item {
        items.push(done.finish());
    }
    items.retain(|blocks| !blocks.is_empty());
    if !items.is_empty() {
        flow.push(Block::List(List { start, items }));
    }
}

fn preformatted(element: Element<'_>, reading: Reading<'_>) -> Option<Code> {
    let mut text = String::new();
    for child in visible(element, reading) {
        match child {
            Child::Text(part) => text.push_str(&part.replace("\r\n", "\n").replace('\r', "\n")),
            Child::Element(inner) if inner.name() == "br" => text.push('\n'),
            Child::Element(inner)
                if reading.is_article() && matches!(inner.name(), "div" | "p" | "tr" | "li") =>
            {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
            }
            Child::Element(_) => {}
        }
    }
    let text = text.strip_prefix('\n').unwrap_or(&text).trim_end();
    (!text.trim().is_empty()).then(|| Code {
        language: reading.is_article().then(|| language(element)).flatten(),
        text: text.to_owned(),
    })
}

fn language(code: Element<'_>) -> Option<String> {
    let above = [code.parent(), code.parent().and_then(Element::parent)];
    std::iter::once(code)
        .chain(code.descendants().filter(|inner| inner.name() == "code"))
        .chain(above.into_iter().flatten())
        .filter_map(|element| element.attribute("class"))
        .find_map(|classes| {
            classes.split_ascii_whitespace().find_map(|class| {
                LANGUAGE_PREFIXES
                    .iter()
                    .find_map(|prefix| class.strip_prefix(prefix))
                    .filter(|language| !language.is_empty() && *language != "plaintext")
                    .map(str::to_owned)
            })
        })
}

fn visible<'a>(element: Element<'a>, reading: Reading<'_>) -> impl Iterator<Item = Child<'a>> {
    let mut stack = vec![element.children()];
    std::iter::from_fn(move || {
        loop {
            let Some(child) = stack.last_mut()?.next() else {
                stack.pop();
                continue;
            };
            if let Child::Element(inner) = child {
                if inner.traits().has(Traits::SKIPPED) || reading.hides(inner) {
                    continue;
                }
                stack.push(inner.children());
            }
            return Some(child);
        }
    })
}
