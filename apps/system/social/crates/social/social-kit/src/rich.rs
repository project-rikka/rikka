use std::borrow::Cow;
use std::ops::Range;

use rikka_html::Token;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Bold,
    Link(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Marked {
    pub range: Range<usize>,
    pub mark: Mark,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rich {
    text: String,
    marks: Vec<Marked>,
}

impl Rich {
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Rich {
        Rich {
            text: text.into(),
            marks: Vec::new(),
        }
    }

    #[must_use]
    pub fn linked(text: &str) -> Rich {
        let mut rich = Rich::plain(text);
        let mut from = 0;
        while let Some(found) = next_url(&text[from..]) {
            let start = from + found.start;
            let end = from + found.end;
            rich.mark(start..end, Mark::Link(text[start..end].to_owned()));
            from = end;
        }
        rich
    }

    #[must_use]
    pub fn from_html(html: &str) -> Rich {
        let mut rich = Rich::default();
        let mut bold: Vec<usize> = Vec::new();
        let mut links: Vec<(usize, Option<String>)> = Vec::new();
        for token in rikka_html::tokens(html) {
            match token {
                Token::Text(text) => rich.text.push_str(&text),
                Token::Open(tag) => match tag.name() {
                    "br" => rich.text.push('\n'),
                    "p" | "div" if !rich.text.is_empty() && !rich.text.ends_with('\n') => {
                        rich.text.push('\n');
                    }
                    "b" | "strong" => bold.push(rich.text.len()),
                    "a" => {
                        links.push((rich.text.len(), tag.attribute("href").map(Cow::into_owned)))
                    }
                    _ => {}
                },
                Token::Close(name) => match name.as_ref() {
                    "b" | "strong" => {
                        if let Some(start) = bold.pop() {
                            rich.mark(start..rich.text.len(), Mark::Bold);
                        }
                    }
                    "a" => {
                        if let Some((start, Some(url))) = links.pop() {
                            rich.mark(start..rich.text.len(), Mark::Link(url));
                        }
                    }
                    "p" | "div" => rich.text.push('\n'),
                    _ => {}
                },
            }
        }
        let kept = rich.text.trim_end().len();
        rich.text.truncate(kept);
        for marked in &mut rich.marks {
            marked.range.end = marked.range.end.min(kept);
        }
        rich.marks.retain(|marked| !marked.range.is_empty());
        rich
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub fn marks(&self) -> &[Marked] {
        &self.marks
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    pub fn push(&mut self, text: &str) {
        self.text.push_str(text);
    }

    pub fn push_marked(&mut self, text: &str, mark: Mark) {
        let start = self.text.len();
        self.text.push_str(text);
        self.mark(start..self.text.len(), mark);
    }

    pub fn mark(&mut self, range: Range<usize>, mark: Mark) {
        let fits = range.start < range.end
            && range.end <= self.text.len()
            && self.text.is_char_boundary(range.start)
            && self.text.is_char_boundary(range.end);
        if fits {
            self.marks.push(Marked { range, mark });
        }
    }

    pub fn mark_utf16(&mut self, offset: usize, length: usize, mark: Mark) {
        let (Some(start), Some(end)) = (
            self.byte_of_utf16(offset),
            self.byte_of_utf16(offset + length),
        ) else {
            return;
        };
        self.mark(start..end, mark);
    }

    fn byte_of_utf16(&self, units: usize) -> Option<usize> {
        let mut counted = 0;
        for (at, character) in self.text.char_indices() {
            if counted == units {
                return Some(at);
            }
            counted += character.len_utf16();
            if counted > units {
                return None;
            }
        }
        (counted == units).then_some(self.text.len())
    }

    pub fn links(&self) -> impl Iterator<Item = (Range<usize>, &str)> {
        self.marks.iter().filter_map(|marked| match &marked.mark {
            Mark::Link(url) => Some((marked.range.clone(), url.as_str())),
            Mark::Bold => None,
        })
    }
}

const SCHEMES: [&str; 2] = ["https://", "http://"];
const TRAILING: [char; 8] = ['.', ',', '!', '?', ')', ']', ':', ';'];

fn next_url(text: &str) -> Option<Range<usize>> {
    let mut from = 0;
    loop {
        let start = from
            + SCHEMES
                .iter()
                .filter_map(|scheme| text[from..].find(scheme))
                .min()?;
        let rest = &text[start..];
        let length = rest.find(ends_url).unwrap_or(rest.len());
        let url = rest[..length].trim_end_matches(TRAILING);
        let scheme = SCHEMES
            .iter()
            .find(|scheme| url.starts_with(**scheme))
            .map_or(1, |scheme| scheme.len());
        if url.len() > scheme {
            return Some(start..start + url.len());
        }
        from = start + scheme;
    }
}

fn ends_url(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '<' | '>'
                | '"'
                | '\u{300c}'
                | '\u{300d}'
                | '\u{ff08}'
                | '\u{ff09}'
                | '\u{3001}'
                | '\u{3002}'
        )
}
