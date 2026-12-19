use std::ops::Range;

use crate::id::UserId;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rich {
    text: String,
    spans: Vec<Span>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub mark: Mark,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Mention {
        handle: String,
        user: Option<UserId>,
    },
    Hashtag(String),
    Cashtag(String),
    Link {
        url: String,
        display: String,
    },
    Bold,
    Italic,
}

impl Rich {
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Rich {
        Rich {
            text: text.into(),
            spans: Vec::new(),
        }
    }

    #[must_use]
    pub fn new(text: String, mut spans: Vec<Span>) -> Rich {
        spans.retain(|span| {
            span.range.start < span.range.end
                && span.range.end <= text.len()
                && text.is_char_boundary(span.range.start)
                && text.is_char_boundary(span.range.end)
        });
        spans.sort_by_key(|span| (span.range.start, span.range.end));
        Rich { text, spans }
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    pub fn pieces(&self) -> impl Iterator<Item = (&str, Option<&Mark>)> {
        let mut pieces = Vec::new();
        let mut at = 0;
        for span in &self.spans {
            if !matches!(span.mark, Mark::Bold | Mark::Italic) && span.range.start >= at {
                if span.range.start > at {
                    pieces.push((&self.text[at..span.range.start], None));
                }
                pieces.push((&self.text[span.range.clone()], Some(&span.mark)));
                at = span.range.end;
            }
        }
        if at < self.text.len() {
            pieces.push((&self.text[at..], None));
        }
        pieces.into_iter()
    }

    pub fn styles(&self) -> impl Iterator<Item = &Span> {
        self.spans
            .iter()
            .filter(|span| matches!(span.mark, Mark::Bold | Mark::Italic))
    }
}
