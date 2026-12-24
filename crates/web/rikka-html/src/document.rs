use std::borrow::Cow;
use std::fmt;

use crate::selector::Selector;
use crate::token::{Attributes, Tag, Token, tokens};
use crate::traits::Traits;

const BYTES_PER_NODE: usize = 48;
const DEEPEST_OPEN: usize = 256;

#[derive(Debug)]
pub struct Document<'html> {
    nodes: Vec<Node<'html>>,
}

#[derive(Debug)]
struct Node<'html> {
    parent: usize,
    end: usize,
    content: Content<'html>,
}

#[derive(Debug)]
enum Content<'html> {
    Root,
    Element {
        name: Cow<'html, str>,
        traits: Traits,
        attributes: Attributes<'html>,
    },
    Text(Cow<'html, str>),
}

impl Node<'_> {
    fn traits(&self) -> Traits {
        match &self.content {
            Content::Element { traits, .. } => *traits,
            Content::Root | Content::Text(_) => Traits::default(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Element<'a> {
    document: &'a Document<'a>,
    index: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Child<'a> {
    Element(Element<'a>),
    Text(&'a str),
}

impl<'html> Document<'html> {
    #[must_use]
    pub fn parse(html: &'html str) -> Document<'html> {
        let mut builder = Builder {
            nodes: Vec::with_capacity(html.len() / BYTES_PER_NODE + 1),
            open: Vec::new(),
            foreign: None,
            flattened: 0,
        };
        builder.leaf(Content::Root);
        builder.open.push(0);
        for token in tokens(html) {
            match token {
                Token::Text(text) => {
                    builder.leaf(Content::Text(text));
                }
                Token::Open(tag) => builder.start(tag),
                Token::Close(name) => builder.end(&name),
            }
        }
        builder.pop_to(0);
        Document {
            nodes: builder.nodes,
        }
    }

    pub fn select<'a>(&'a self, selector: &'a Selector) -> impl Iterator<Item = Element<'a>> {
        self.selected(1..self.nodes.len(), selector)
    }

    pub fn text(&self) -> impl Iterator<Item = &str> {
        self.texts(0)
    }

    pub(crate) fn children(&self) -> impl Iterator<Item = Child<'_>> {
        self.children_of(0)
    }

    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn node(&self, index: usize) -> Option<Child<'_>> {
        match &self.nodes[index].content {
            Content::Text(text) => Some(Child::Text(text)),
            Content::Element { .. } => self.element(index).map(Child::Element),
            Content::Root => None,
        }
    }

    fn children_of(&self, index: usize) -> impl Iterator<Item = Child<'_>> {
        let end = self.nodes[index].end;
        let mut at = index + 1;
        std::iter::from_fn(move || {
            if at >= end {
                return None;
            }
            let child = at;
            at = self.nodes[child].end;
            Some(match &self.nodes[child].content {
                Content::Text(text) => Child::Text(text),
                Content::Root | Content::Element { .. } => Child::Element(Element {
                    document: self,
                    index: child,
                }),
            })
        })
    }

    fn selected<'a>(
        &'a self,
        range: std::ops::Range<usize>,
        selector: &'a Selector,
    ) -> impl Iterator<Item = Element<'a>> {
        range
            .filter_map(move |index| self.element(index))
            .filter(move |element| selector.matches(*element))
    }

    fn texts(&self, index: usize) -> impl Iterator<Item = &str> {
        self.nodes[index + 1..self.nodes[index].end]
            .iter()
            .filter_map(|node| match &node.content {
                Content::Text(text) => Some(&**text),
                Content::Root | Content::Element { .. } => None,
            })
    }

    fn element(&self, index: usize) -> Option<Element<'_>> {
        matches!(self.nodes[index].content, Content::Element { .. }).then_some(Element {
            document: self,
            index,
        })
    }
}

impl<'a> Element<'a> {
    pub(crate) fn traits(self) -> Traits {
        self.document.nodes[self.index].traits()
    }

    pub(crate) fn attributes(self) -> impl Iterator<Item = (&'a str, &'a str)> {
        match &self.document.nodes[self.index].content {
            Content::Element { attributes, .. } => Some(attributes.iter()),
            Content::Root | Content::Text(_) => None,
        }
        .into_iter()
        .flatten()
    }

    pub(crate) fn index(self) -> usize {
        self.index
    }

    pub(crate) fn end(self) -> usize {
        self.document.nodes[self.index].end
    }

    #[must_use]
    pub fn name(self) -> &'a str {
        match &self.document.nodes[self.index].content {
            Content::Element { name, .. } => name,
            Content::Root | Content::Text(_) => "",
        }
    }

    #[must_use]
    pub fn attribute(self, name: &str) -> Option<Cow<'a, str>> {
        match &self.document.nodes[self.index].content {
            Content::Element { attributes, .. } => attributes.get(name),
            Content::Root | Content::Text(_) => None,
        }
    }

    #[must_use]
    pub fn has_class(self, class: &str) -> bool {
        self.attribute("class")
            .is_some_and(|classes| classes.split_ascii_whitespace().any(|known| known == class))
    }

    #[must_use]
    pub fn parent(self) -> Option<Element<'a>> {
        self.document
            .element(self.document.nodes[self.index].parent)
    }

    pub fn text(self) -> impl Iterator<Item = &'a str> {
        self.document.texts(self.index)
    }

    pub(crate) fn children(self) -> impl Iterator<Item = Child<'a>> {
        self.document.children_of(self.index)
    }

    pub(crate) fn descendants(self) -> impl Iterator<Item = Element<'a>> {
        let document = self.document;
        (self.index + 1..document.nodes[self.index].end).filter_map(|index| document.element(index))
    }

    pub fn select(self, selector: &'a Selector) -> impl Iterator<Item = Element<'a>> {
        self.document.selected(
            self.index + 1..self.document.nodes[self.index].end,
            selector,
        )
    }
}

impl fmt::Debug for Element<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Element")
            .field("name", &self.name())
            .field("index", &self.index)
            .finish()
    }
}

struct Builder<'html> {
    nodes: Vec<Node<'html>>,
    open: Vec<usize>,
    foreign: Option<usize>,
    flattened: usize,
}

impl<'html> Builder<'html> {
    fn name(&self, depth: usize) -> &str {
        match &self.nodes[self.open[depth]].content {
            Content::Element { name, .. } => name,
            Content::Root | Content::Text(_) => "",
        }
    }

    fn traits(&self, depth: usize) -> Traits {
        self.nodes[self.open[depth]].traits()
    }

    fn leaf(&mut self, content: Content<'html>) -> usize {
        let index = self.nodes.len();
        self.nodes.push(Node {
            parent: self.open.last().copied().unwrap_or(0),
            end: index + 1,
            content,
        });
        index
    }

    fn start(&mut self, tag: Tag<'html>) {
        let traits = Traits::of(tag.name());
        let foreign = self.foreign.is_some();
        if !foreign {
            self.imply_end(tag.name(), traits);
        }
        let opens_foreign = traits.has(Traits::FOREIGN);
        let childless =
            traits.has(Traits::VOID) || (tag.is_self_closing() && (foreign || opens_foreign));
        if !childless && self.open.len() >= DEEPEST_OPEN {
            self.pop_to(DEEPEST_OPEN);
            self.flattened += 1;
        }
        let (name, attributes) = tag.into_parts();
        let index = self.leaf(Content::Element {
            name,
            traits,
            attributes,
        });
        if childless {
            return;
        }
        if opens_foreign && !foreign {
            self.foreign = Some(self.open.len());
        }
        self.open.push(index);
    }

    fn end(&mut self, name: &str) {
        if self.flattened > 0 {
            self.pop_to(DEEPEST_OPEN);
            self.flattened -= 1;
            return;
        }
        let traits = Traits::of(name);
        let blockers = match (traits.has(Traits::SPECIAL), traits.has(Traits::TABLE_PART)) {
            (true, true) => Traits::TABLE_SCOPE,
            (true, false) => Traits::SCOPE,
            (false, _) => Traits::SPECIAL,
        };
        for depth in (1..self.open.len()).rev() {
            if self.name(depth) == name {
                self.pop_to(depth);
                return;
            }
            if self.traits(depth).has(blockers) {
                return;
            }
        }
    }

    fn imply_end(&mut self, name: &str, traits: Traits) {
        if traits == Traits::default() {
            return;
        }
        match name {
            "li" => self.close_item(&["li"]),
            "dd" | "dt" => self.close_item(&["dd", "dt"]),
            "option" => self.pop_named("option"),
            "optgroup" => {
                self.pop_named("option");
                self.pop_named("optgroup");
            }
            "tr" => self.clear_to(|builder, depth| builder.traits(depth).has(Traits::ROW_GROUP)),
            "td" | "th" => self.clear_to(|builder, depth| builder.name(depth) == "tr"),
            "tbody" | "thead" | "tfoot" => self.clear_to(|_, _| false),
            _ if traits.has(Traits::HEADING) => {
                let top = self.open.len() - 1;
                if self.traits(top).has(Traits::HEADING) {
                    self.pop_to(top);
                }
            }
            _ => {}
        }
        if traits.has(Traits::CLOSES_PARAGRAPH) {
            self.close_paragraph();
        }
    }

    fn pop_named(&mut self, name: &str) {
        let top = self.open.len() - 1;
        if self.name(top) == name {
            self.pop_to(top);
        }
    }

    fn close_item(&mut self, names: &[&str]) {
        for depth in (1..self.open.len()).rev() {
            if names.contains(&self.name(depth)) {
                self.pop_to(depth);
                return;
            }
            let traits = self.traits(depth);
            if traits.has(Traits::SPECIAL) && !traits.has(Traits::ITEM_OPENER) {
                return;
            }
        }
    }

    fn close_paragraph(&mut self) {
        for depth in (1..self.open.len()).rev() {
            let open = self.name(depth);
            if open == "p" {
                self.pop_to(depth);
                return;
            }
            if open == "button" || self.traits(depth).has(Traits::SCOPE) {
                return;
            }
        }
    }

    fn clear_to(&mut self, keeps: impl Fn(&Self, usize) -> bool) {
        let Some(table) = (1..self.open.len())
            .rev()
            .find(|depth| self.traits(*depth).has(Traits::TABLE_SCOPE))
        else {
            return;
        };
        let kept = (table + 1..self.open.len())
            .rev()
            .find(|depth| keeps(self, *depth))
            .unwrap_or(table);
        self.pop_to(kept + 1);
    }

    fn pop_to(&mut self, depth: usize) {
        let end = self.nodes.len();
        for index in self.open.drain(depth..) {
            self.nodes[index].end = end;
        }
        self.foreign = self.foreign.filter(|opened| *opened < depth);
        if depth < DEEPEST_OPEN {
            self.flattened = 0;
        }
    }
}
