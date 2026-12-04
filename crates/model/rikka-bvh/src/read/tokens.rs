use std::str::FromStr;

use rikka_model_core::{Error, Result};

pub(super) struct Tokens<'a> {
    text: &'a [u8],
    at: usize,
    line: usize,
}

impl<'a> Tokens<'a> {
    pub(super) fn new(text: &'a [u8]) -> Self {
        let at = match text.starts_with(b"\xEF\xBB\xBF") {
            true => 3,
            false => 0,
        };
        Self { text, at, line: 1 }
    }

    pub(super) fn line(&self) -> usize {
        self.line
    }

    pub(super) fn remaining(&self) -> usize {
        self.text.len() - self.at
    }

    pub(super) fn next(&mut self) -> Option<&'a [u8]> {
        self.skip_space();
        let start = self.at;
        let first = *self.text.get(start)?;
        if is_brace(first) {
            self.at += 1;
            return Some(&self.text[start..self.at]);
        }
        while self
            .text
            .get(self.at)
            .is_some_and(|byte| !byte.is_ascii_whitespace() && !is_brace(*byte))
        {
            self.at += 1;
        }
        Some(&self.text[start..self.at])
    }

    pub(super) fn rest_of_line(&mut self) -> &'a [u8] {
        while self
            .text
            .get(self.at)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
        {
            self.at += 1;
        }
        let start = self.at;
        while self
            .text
            .get(self.at)
            .is_some_and(|byte| !matches!(byte, b'\n' | b'\r'))
        {
            self.at += 1;
        }
        self.text[start..self.at].trim_ascii_end()
    }

    pub(super) fn expect(&mut self, word: &str) -> Result<()> {
        match self.next() {
            Some(found) if found.eq_ignore_ascii_case(word.as_bytes()) => Ok(()),
            found => Err(self.damaged(&format!("expected \"{word}\""), found)),
        }
    }

    pub(super) fn label(&mut self, word: &str) -> Result<()> {
        let found = self.next();
        let Some(found) = found else {
            return Err(self.damaged(&format!("expected \"{word}:\""), None));
        };
        match found.strip_suffix(b":") {
            Some(stem) if stem.eq_ignore_ascii_case(word.as_bytes()) => Ok(()),
            None if found.eq_ignore_ascii_case(word.as_bytes()) => self.expect(":"),
            _ => Err(self.damaged(&format!("expected \"{word}:\""), Some(found))),
        }
    }

    pub(super) fn value<T: FromStr>(&mut self, what: &str) -> Result<T> {
        let found = self.next();
        found
            .and_then(|word| std::str::from_utf8(word).ok())
            .and_then(|word| word.parse().ok())
            .ok_or_else(|| self.damaged(&format!("expected {what}"), found))
    }

    pub(super) fn damaged(&self, expected: &str, found: Option<&[u8]>) -> Error {
        let found = match found {
            Some(word) => format!("\"{}\"", String::from_utf8_lossy(word)),
            None => "the end of the file".to_owned(),
        };
        Error::Damaged(format!("line {}: {expected}, found {found}", self.line))
    }

    fn skip_space(&mut self) {
        while let Some(byte) = self.text.get(self.at) {
            match byte {
                b'\n' => self.line += 1,
                byte if byte.is_ascii_whitespace() => {}
                _ => break,
            }
            self.at += 1;
        }
    }
}

fn is_brace(byte: u8) -> bool {
    matches!(byte, b'{' | b'}')
}
