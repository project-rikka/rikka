use std::borrow::Cow;
use std::collections::HashMap;

use crate::error::{Error, Result};

const MAX_EXPANDED: usize = 64 * 1024 * 1024;
const MAX_NESTING: usize = 8;
const DOCTYPE: &str = "<!DOCTYPE";
const ENTITY: &str = "<!ENTITY";
const VERBATIM: [(&str, &str); 3] = [("<!--", "-->"), ("<![CDATA[", "]]>"), ("<?", "?>")];

struct Entities<'a> {
    values: HashMap<&'a str, &'a str>,
}

struct Expansion {
    text: String,
    nesting: usize,
}

#[derive(Default)]
struct Expansions<'a> {
    known: HashMap<&'a str, Expansion>,
    bytes: usize,
}

pub(crate) fn expanded(source: &str) -> Result<Cow<'_, str>> {
    let Some((entities, body)) = declared(source) else {
        return Ok(Cow::Borrowed(source));
    };
    if entities.values.is_empty() || !source[body..].contains('&') {
        return Ok(Cow::Borrowed(source));
    }
    let mut expansions = Expansions::default();
    let mut text = String::with_capacity(source.len());
    text.push_str(&source[..body]);
    let mut rest = &source[body..];
    while let Some(at) = rest.find(['&', '<']) {
        text.push_str(&rest[..at]);
        rest = &rest[at..];
        let verbatim = VERBATIM
            .iter()
            .find(|(open, _)| rest.starts_with(open))
            .map(|(_, close)| rest.find(close).map_or(rest.len(), |end| end + close.len()));
        let taken = match verbatim {
            Some(length) => {
                text.push_str(&rest[..length]);
                length
            }
            None => entities.reference(rest, &mut expansions, &mut text)?,
        };
        rest = &rest[taken..];
    }
    text.push_str(rest);
    Ok(Cow::Owned(text))
}

impl<'a> Entities<'a> {
    fn reference(
        &self,
        text: &str,
        expansions: &mut Expansions<'a>,
        out: &mut String,
    ) -> Result<usize> {
        let Some((name, value)) = self.named(text) else {
            out.push_str(&text[..1]);
            return Ok(1);
        };
        self.expand(name, value, 0, expansions)?;
        out.push_str(&expansions.known[name].text);
        if out.len() > MAX_EXPANDED {
            return Err(Error::TooComplex);
        }
        Ok(name.len() + 2)
    }

    fn expand(
        &self,
        name: &'a str,
        value: &'a str,
        depth: usize,
        expansions: &mut Expansions<'a>,
    ) -> Result<usize> {
        let known = expansions.known.get(name).map(|known| known.nesting);
        if depth + known.unwrap_or(1) > MAX_NESTING {
            return Err(Error::TooComplex);
        }
        if let Some(nesting) = known {
            return Ok(nesting);
        }
        let mut text = String::new();
        let mut nesting = 1;
        let mut rest = value;
        while let Some(at) = rest.find('&') {
            text.push_str(&rest[..at]);
            rest = &rest[at..];
            let taken = match self.named(rest) {
                Some((inner, inner_value)) => {
                    let inner_nesting = self.expand(inner, inner_value, depth + 1, expansions)?;
                    nesting = nesting.max(1 + inner_nesting);
                    text.push_str(&expansions.known[inner].text);
                    if text.len() > MAX_EXPANDED {
                        return Err(Error::TooComplex);
                    }
                    inner.len() + 2
                }
                None => {
                    text.push('&');
                    1
                }
            };
            rest = &rest[taken..];
        }
        text.push_str(rest);
        expansions.bytes = expansions.bytes.saturating_add(text.len());
        if expansions.bytes > MAX_EXPANDED {
            return Err(Error::TooComplex);
        }
        expansions.known.insert(name, Expansion { text, nesting });
        Ok(nesting)
    }

    fn named(&self, text: &str) -> Option<(&'a str, &'a str)> {
        let rest = text.strip_prefix('&')?;
        let end = rest.find(|character: char| {
            !(character.is_alphanumeric() || matches!(character, '_' | '-' | '.' | ':'))
        })?;
        let (&name, &value) = self.values.get_key_value(&rest[..end])?;
        rest[end..].starts_with(';').then_some((name, value))
    }
}

fn declared(source: &str) -> Option<(Entities<'_>, usize)> {
    let start = source.find(DOCTYPE)?;
    let subset = start + source[start..].find(['[', '>'])?;
    if !source[subset..].starts_with('[') {
        return None;
    }
    let mut values = HashMap::new();
    let mut at = subset + 1;
    loop {
        let rest = &source[at..];
        let rest = rest.trim_start();
        at = source.len() - rest.len();
        if let Some(after) = rest.strip_prefix(']') {
            let close = after.find('>')?;
            return Some((Entities { values }, at + 1 + close + 1));
        }
        if rest.starts_with("<!--") {
            at += rest.find("-->")? + 3;
            continue;
        }
        if let Some(declaration) = rest.strip_prefix(ENTITY) {
            let declaration = declaration.trim_start();
            let (name, value) = declaration.split_once(char::is_whitespace)?;
            let value = value.trim_start();
            if let Some(quote) = value
                .chars()
                .next()
                .filter(|quote| matches!(quote, '"' | '\''))
                && name != "%"
            {
                let literal = &value[1..];
                let literal = &literal[..literal.find(quote)?];
                values.entry(name).or_insert(literal);
            }
        }
        at += markup_length(rest)?;
    }
}

fn markup_length(markup: &str) -> Option<usize> {
    if markup.starts_with('%') {
        return markup.find(';').map(|end| end + 1);
    }
    if !markup.starts_with('<') {
        return None;
    }
    let mut quote = None;
    for (index, character) in markup.char_indices() {
        match (quote, character) {
            (None, '"' | '\'') => quote = Some(character),
            (Some(open), _) if open == character => quote = None,
            (None, '>') => return Some(index + 1),
            _ => {}
        }
    }
    None
}
