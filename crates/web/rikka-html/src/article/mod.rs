mod classes;
mod links;
mod measures;
mod noise;
mod root;
mod survey;

use std::rc::Rc;

use url::Url;

use crate::document::{Child, Document, Element};
use crate::markdown;

use links::Links;
use measures::Measures;
use noise::Strictness;
use survey::Facts;

const LEAST_READABLE: u32 = 200;
const LEAST_CERTAIN: u32 = 1_000;
const LEAST_SHARE: u32 = 4;

/// The readable part of a web page: its main text as Markdown, without menus, notices, sharing
/// buttons and the like.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Article {
    title: Option<String>,
    published: Option<String>,
    markdown: String,
    sparse: bool,
}

impl Article {
    /// Reads the page served at `address`, against which its links are resolved. Links to the same
    /// site are written from its root, as `/path`.
    #[must_use]
    pub fn read(html: &str, address: &Url) -> Article {
        let document = Document::parse(html);
        let links = Links::new(address);
        let cleaned = Cleaned::choose(&document, &links);
        let title = title(&document);
        Article {
            published: published(&document),
            markdown: markdown::article(&document, &cleaned, title.as_deref()),
            sparse: cleaned.weight < LEAST_READABLE,
            title,
        }
    }

    #[must_use]
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// When the page says it was published, as it writes it.
    #[must_use]
    pub fn published(&self) -> Option<&str> {
        self.published.as_deref()
    }

    #[must_use]
    pub fn markdown(&self) -> &str {
        &self.markdown
    }

    #[must_use]
    pub fn into_markdown(self) -> String {
        self.markdown
    }

    /// Whether the page holds next to no text, as pages drawn by scripts do.
    #[must_use]
    pub fn is_sparse(&self) -> bool {
        self.sparse
    }
}

#[derive(Debug)]
pub(crate) struct Cleaned<'a> {
    pub(crate) root: Option<Element<'a>>,
    pub(crate) links: &'a Links<'a>,
    facts: Rc<[Facts]>,
    omitted: Vec<bool>,
    weight: u32,
}

impl<'a> Cleaned<'a> {
    pub(crate) fn omits(&self, element: Element<'_>) -> bool {
        self.omitted[element.index()]
    }

    pub(crate) fn is_styled(&self, element: Element<'_>) -> bool {
        self.facts[element.index()].has(Facts::STYLED)
    }

    fn choose(document: &'a Document<'a>, links: &'a Links<'a>) -> Cleaned<'a> {
        let facts: Rc<[Facts]> = survey::survey(document, links).into();
        let lengths = measures::lengths(document, &facts);
        let visible = Measures::of(document, &facts, &lengths, &vec![false; document.len()]);
        let clean = |strictness: Strictness| {
            let omitted = noise::omitted(document, &facts, &visible, strictness);
            let kept = Measures::of(document, &facts, &lengths, &omitted);
            let root = root::find(document, &facts, &kept);
            let weight = match root {
                Some(root) => kept.weight(root.index()..root.end()),
                None => kept.weight(0..document.len()),
            };
            Cleaned {
                root,
                links,
                facts: Rc::clone(&facts),
                omitted,
                weight,
            }
        };

        let strict = clean(Strictness::Full);
        let total = visible.weight(0..document.len());
        if strict.weight >= LEAST_CERTAIN || strict.weight >= total / LEAST_SHARE {
            return strict;
        }
        let lenient = clean(Strictness::Structure);
        match lenient.weight > strict.weight {
            true => Cleaned {
                root: None,
                ..lenient
            },
            false => strict,
        }
    }
}

fn title(document: &Document<'_>) -> Option<String> {
    meta(document, &["og:title"]).or_else(|| {
        elements(document)
            .find(|element| element.name() == "title")
            .and_then(|title| tidied(&title.text().collect::<String>()))
    })
}

fn published(document: &Document<'_>) -> Option<String> {
    meta(document, &["article:published_time", "date", "dc.date"])
}

fn meta(document: &Document<'_>, names: &[&str]) -> Option<String> {
    let named = |element: &Element<'_>| {
        element.name() == "meta"
            && ["property", "name"].into_iter().any(|key| {
                element
                    .attribute(key)
                    .is_some_and(|name| names.iter().any(|known| known.eq_ignore_ascii_case(&name)))
            })
    };
    elements(document)
        .take_while(|element| element.name() != "body")
        .filter(named)
        .find_map(|element| tidied(&element.attribute("content")?))
}

fn elements<'a>(document: &'a Document<'a>) -> impl Iterator<Item = Element<'a>> {
    (1..document.len()).filter_map(|index| match document.node(index) {
        Some(Child::Element(element)) => Some(element),
        Some(Child::Text(_)) | None => None,
    })
}

fn tidied(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    (!words.is_empty()).then(|| words.join(" "))
}
