use std::borrow::Cow;

use memchr::{memchr, memmem};

use crate::entities::decode;

const RAW_TEXT: [&str; 7] = [
    "script", "style", "iframe", "noembed", "noframes", "noscript", "xmp",
];
const ESCAPABLE_RAW_TEXT: [&str; 2] = ["textarea", "title"];
const MOST_UNFINISHED_TAGS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token<'a> {
    Text(Cow<'a, str>),
    Open(Tag<'a>),
    Close(Cow<'a, str>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag<'a> {
    name: Cow<'a, str>,
    attributes: Attributes<'a>,
    self_closing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Attributes<'a>(&'a str);

enum Step<'a> {
    Attribute { name: &'a str, value: &'a str },
    End { self_closing: bool },
}

struct Scanner<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Tag<'a> {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn attribute(&self, name: &str) -> Option<Cow<'a, str>> {
        self.attributes.get(name)
    }

    pub fn attributes(&self) -> impl Iterator<Item = (Cow<'a, str>, Cow<'a, str>)> {
        self.attributes
            .iter()
            .map(|(name, value)| (lowercase(name), decode(value)))
    }

    #[must_use]
    pub fn is_self_closing(&self) -> bool {
        self.self_closing
    }

    pub(crate) fn into_parts(self) -> (Cow<'a, str>, Attributes<'a>) {
        (self.name, self.attributes)
    }
}

impl<'a> Attributes<'a> {
    pub(crate) fn get(self, name: &str) -> Option<Cow<'a, str>> {
        self.iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .map(|(_, value)| decode(value))
    }

    pub(crate) fn iter(self) -> impl Iterator<Item = (&'a str, &'a str)> {
        let mut scanner = Scanner {
            text: self.0,
            at: 0,
        };
        std::iter::from_fn(move || match scanner.step()? {
            Step::Attribute { name, value } => Some((name, value)),
            Step::End { .. } => None,
        })
    }
}

impl<'a> Scanner<'a> {
    fn step(&mut self) -> Option<Step<'a>> {
        let bytes = self.text.as_bytes();
        loop {
            self.at = skip_spaces(bytes, self.at);
            match bytes.get(self.at)? {
                b'>' => {
                    self.at += 1;
                    return Some(Step::End {
                        self_closing: false,
                    });
                }
                b'/' if bytes.get(self.at + 1) == Some(&b'>') => {
                    self.at += 2;
                    return Some(Step::End { self_closing: true });
                }
                b'/' => self.at += 1,
                _ => break,
            }
        }
        let start = self.at;
        self.at += 1;
        while bytes
            .get(self.at)
            .is_some_and(|byte| !byte.is_ascii_whitespace() && !matches!(byte, b'=' | b'>' | b'/'))
        {
            self.at += 1;
        }
        let name = &self.text[start..self.at];
        self.at = skip_spaces(bytes, self.at);
        if bytes.get(self.at) != Some(&b'=') {
            return Some(Step::Attribute { name, value: "" });
        }
        self.at = skip_spaces(bytes, self.at + 1);
        let value = match bytes.get(self.at)? {
            quote @ (b'"' | b'\'') => {
                let start = self.at + 1;
                let end = start + memchr(*quote, &bytes[start..])?;
                self.at = end + 1;
                start..end
            }
            _ => {
                let start = self.at;
                while bytes.get(self.at).is_some_and(|byte| {
                    !byte.is_ascii_whitespace()
                        && *byte != b'>'
                        && !(*byte == b'/' && bytes.get(self.at + 1) == Some(&b'>'))
                }) {
                    self.at += 1;
                }
                start..self.at
            }
        };
        Some(Step::Attribute {
            name,
            value: &self.text[value],
        })
    }
}

#[derive(Clone, Debug)]
pub struct Tokens<'a> {
    html: &'a str,
    at: usize,
    raw: Option<Raw>,
    pending: Option<Found<'a>>,
    unfinished_tags: usize,
}

#[derive(Clone, Copy, Debug)]
struct Raw {
    name: &'static str,
    escapable: bool,
}

#[must_use]
pub fn tokens(html: &str) -> Tokens<'_> {
    Tokens {
        html,
        at: 0,
        raw: None,
        pending: None,
        unfinished_tags: 0,
    }
}

#[derive(Clone, Debug)]
enum Markup<'a> {
    Skipped,
    Token(Token<'a>),
}

#[derive(Clone, Debug)]
struct Found<'a> {
    markup: Markup<'a>,
    end: usize,
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        if let Some(raw) = self.raw.take()
            && let Some(text) = self.raw_text(raw)
        {
            return Some(text);
        }
        loop {
            let found = match self.pending.take() {
                Some(found) => found,
                None => {
                    let (text_end, found) = self.next_markup();
                    if text_end > self.at {
                        let text = &self.html[self.at..text_end];
                        self.at = text_end;
                        self.pending = found;
                        return Some(Token::Text(decode(text)));
                    }
                    found?
                }
            };
            let Found { markup, end } = found;
            self.at = end;
            if let Markup::Token(token) = markup {
                if let Token::Open(tag) = &token {
                    self.raw = raw_of(tag.name());
                }
                return Some(token);
            }
        }
    }
}

impl<'a> Tokens<'a> {
    fn next_markup(&mut self) -> (usize, Option<Found<'a>>) {
        let mut from = self.at;
        while self.unfinished_tags < MOST_UNFINISHED_TAGS
            && let Some(offset) = memchr(b'<', &self.html.as_bytes()[from..])
        {
            let start = from + offset;
            if let Some(found) = markup_at(self.html, start) {
                return (start, Some(found));
            }
            if names_tag(&self.html[start + 1..]) {
                self.unfinished_tags += 1;
            }
            from = start + 1;
        }
        (self.html.len(), None)
    }

    fn raw_text(&mut self, raw: Raw) -> Option<Token<'a>> {
        let rest = &self.html[self.at..];
        let end = closing(rest, raw.name).unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        let text = &rest[..end];
        self.at += end;
        Some(Token::Text(match raw.escapable {
            true => decode(text),
            false => Cow::Borrowed(text),
        }))
    }
}

fn raw_of(name: &str) -> Option<Raw> {
    let listed = |names: &[&'static str]| names.iter().copied().find(|known| *known == name);
    listed(&RAW_TEXT)
        .map(|name| Raw {
            name,
            escapable: false,
        })
        .or_else(|| {
            listed(&ESCAPABLE_RAW_TEXT).map(|name| Raw {
                name,
                escapable: true,
            })
        })
}

fn closing(text: &str, name: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    memmem::find_iter(bytes, b"</").find(|start| {
        let after = start + 2 + name.len();
        let named = bytes
            .get(start + 2..after)
            .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name.as_bytes()));
        let ended = bytes
            .get(after)
            .is_none_or(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>'));
        named && ended
    })
}

fn names_tag(markup: &str) -> bool {
    markup
        .strip_prefix('/')
        .unwrap_or(markup)
        .starts_with(|character: char| character.is_ascii_alphabetic())
}

fn markup_at(html: &str, start: usize) -> Option<Found<'_>> {
    let found = |markup, end| Some(Found { markup, end });
    let rest = &html[start..];
    if let Some(comment) = rest.strip_prefix("<!--") {
        let end = memmem::find(comment.as_bytes(), b"-->")
            .map_or(html.len(), |index| start + 4 + index + 3);
        return found(Markup::Skipped, end);
    }
    let bytes = rest.as_bytes();
    match bytes.get(1)? {
        b'!' | b'?' => {
            let end = rest.find('>').map_or(html.len(), |index| start + index + 1);
            found(Markup::Skipped, end)
        }
        b'/' if bytes.get(2).is_some_and(u8::is_ascii_alphabetic) => {
            let (name, after) = name_at(rest, 2);
            let close = rest[after..].find('>')?;
            found(Markup::Token(Token::Close(name)), start + after + close + 1)
        }
        byte if byte.is_ascii_alphabetic() => {
            let (name, after) = name_at(rest, 1);
            let (attributes, self_closing, end) = attributes_at(rest, after)?;
            found(
                Markup::Token(Token::Open(Tag {
                    name,
                    attributes,
                    self_closing,
                })),
                start + end,
            )
        }
        _ => None,
    }
}

fn name_at(text: &str, from: usize) -> (Cow<'_, str>, usize) {
    let length = text[from..]
        .bytes()
        .take_while(|byte| !byte.is_ascii_whitespace() && !matches!(byte, b'/' | b'>'))
        .count();
    (lowercase(&text[from..from + length]), from + length)
}

fn lowercase(name: &str) -> Cow<'_, str> {
    match name.bytes().any(|byte| byte.is_ascii_uppercase()) {
        true => Cow::Owned(name.to_ascii_lowercase()),
        false => Cow::Borrowed(name),
    }
}

fn attributes_at(text: &str, from: usize) -> Option<(Attributes<'_>, bool, usize)> {
    let mut scanner = Scanner {
        text: &text[from..],
        at: 0,
    };
    loop {
        if let Step::End { self_closing } = scanner.step()? {
            let source = &scanner.text[..scanner.at];
            return Some((Attributes(source), self_closing, from + scanner.at));
        }
    }
}

fn skip_spaces(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}
