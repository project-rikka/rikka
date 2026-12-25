use crate::article::Cleaned;
use crate::document::Element;

use super::css;
use super::phrasing::Style;

const DEEPEST_ELEMENT: usize = 256;
const DEEPEST_NESTING: usize = 16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Link {
    #[default]
    Absent,
    Wordless,
    Worded,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Reading<'r> {
    elements: usize,
    nesting: usize,
    link: Link,
    cleaned: Option<&'r Cleaned<'r>>,
}

impl<'r> Reading<'r> {
    pub(super) fn article(cleaned: &'r Cleaned<'r>) -> Reading<'r> {
        Reading {
            cleaned: Some(cleaned),
            ..Reading::default()
        }
    }

    pub(super) fn cleaned(self) -> Option<&'r Cleaned<'r>> {
        self.cleaned
    }

    pub(super) fn is_article(self) -> bool {
        self.cleaned.is_some()
    }

    pub(super) fn styled(self, element: Element<'_>, style: Style) -> Style {
        match self.cleaned {
            Some(cleaned) if !cleaned.is_styled(element) => style,
            _ => css::styled(element, style),
        }
    }

    pub(super) fn deeper(self, elements: usize) -> Reading<'r> {
        Reading {
            elements: self.elements + elements,
            ..self
        }
    }

    pub(super) fn nested(self) -> Reading<'r> {
        Reading {
            nesting: self.nesting + 1,
            ..self
        }
    }

    pub(super) fn linked(self, link: Element<'_>) -> Reading<'r> {
        let is_wordless = link.text().all(|text| text.trim().is_empty());
        Reading {
            link: match is_wordless {
                true => Link::Wordless,
                false => Link::Worded,
            },
            ..self
        }
    }

    pub(super) fn link(self) -> Link {
        self.link
    }

    pub(super) fn is_deepest(self) -> bool {
        self.elements >= DEEPEST_ELEMENT
    }

    pub(super) fn may_nest(self) -> bool {
        self.nesting < DEEPEST_NESTING
    }

    pub(super) fn hides(self, element: Element<'_>) -> bool {
        match self.cleaned {
            Some(cleaned) => cleaned.omits(element),
            None => css::is_hidden(element),
        }
    }
}
