use std::path::Path;

use rikka_encoding::{Encoding, UTF_16BE, UTF_16LE};

use crate::error::{Error, Result};
use crate::key::{KeyPath, RootKey};
use crate::value::{Value, ValueType, to_bytes};

const VERSION_4: &str = "REGEDIT4";

const VERSION_5: &str = "Windows Registry Editor Version 5.00";

const VERSION_3_1: &str = "REGEDIT";

const MAX_DWORD_DIGITS: usize = 8;

const BLANKS: [char; 2] = [' ', '\t'];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    CreateKey(KeyPath),
    DeleteKey(KeyPath),
    SetValue {
        key: KeyPath,
        name: String,
        value: Value,
    },
    DeleteValue {
        key: KeyPath,
        name: String,
    },
}

impl Operation {
    #[must_use]
    pub fn key(&self) -> &KeyPath {
        match self {
            Operation::CreateKey(key)
            | Operation::DeleteKey(key)
            | Operation::SetValue { key, .. }
            | Operation::DeleteValue { key, .. } => key,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IgnoredLine {
    pub number: usize,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub applied: usize,
    pub skipped: Vec<KeyPath>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegFile {
    operations: Vec<Operation>,
    ignored: Vec<IgnoredLine>,
}

impl RegFile {
    pub fn parse(bytes: &[u8]) -> Result<RegFile> {
        let decoded = rikka_encoding::decode(bytes);
        let lines = split_lines(&decoded.text);
        let header = lines
            .first()
            .map_or("", |line| line.trim_start_matches(BLANKS));
        if header != VERSION_4 && header != VERSION_5 {
            return Err(if header.starts_with(VERSION_3_1) {
                Error::UnsupportedVersion(header.to_owned())
            } else {
                Error::NotRegFile
            });
        }
        let mut parser = Parser {
            lines,
            next: 1,
            unicode: decoded.encoding == UTF_16LE || decoded.encoding == UTF_16BE,
            encoding: decoded.encoding,
            key: None,
            file: RegFile {
                operations: Vec::new(),
                ignored: Vec::new(),
            },
        };
        parser.run()?;
        Ok(parser.file)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<RegFile> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|source| Error::Read {
            path: path.to_path_buf(),
            source,
        })?;
        RegFile::parse(&bytes)
    }

    #[must_use]
    pub fn operations(&self) -> &[Operation] {
        &self.operations
    }

    #[must_use]
    pub fn ignored(&self) -> &[IgnoredLine] {
        &self.ignored
    }
}

struct Parser<'a> {
    lines: Vec<&'a str>,
    next: usize,
    unicode: bool,
    encoding: &'static Encoding,
    key: Option<KeyPath>,
    file: RegFile,
}

enum Csv<'a> {
    Done,
    Continued(&'a str),
}

impl<'a> Parser<'a> {
    fn run(&mut self) -> Result<()> {
        while let Some((number, line)) = self.next_line() {
            let text = line.trim_start_matches(BLANKS);
            if let Some(rest) = text.strip_prefix('[') {
                self.key_line(number, line, rest)?;
            } else if let Some(rest) = text.strip_prefix('@') {
                self.value(number, line, String::new(), rest);
            } else if let Some(rest) = text.strip_prefix('"') {
                match unescape(rest) {
                    Some((name, rest)) => self.value(number, line, name, rest),
                    None => self.ignore(number, line),
                }
            } else if !text.is_empty() && !text.starts_with(';') {
                self.ignore(number, line);
            }
        }
        Ok(())
    }

    fn next_line(&mut self) -> Option<(usize, &'a str)> {
        let line = *self.lines.get(self.next)?;
        self.next += 1;
        Some((self.next, line))
    }

    fn ignore(&mut self, number: usize, line: &str) {
        self.file.ignored.push(IgnoredLine {
            number,
            text: line.to_owned(),
        });
    }

    fn key_line(&mut self, number: usize, line: &str, rest: &str) -> Result<()> {
        let Some(end) = rest.rfind(']').filter(|_| !rest.starts_with(BLANKS)) else {
            self.ignore(number, line);
            return Ok(());
        };
        let name = &rest[..end];
        if let Some(target) = name.strip_prefix('-') {
            self.key = None;
            if target.starts_with(['H', 'h']) {
                let key = regedit_key(target)
                    .filter(|key| !key.is_root())
                    .ok_or(Error::InvalidDeletion { line: number })?;
                self.file.operations.push(Operation::DeleteKey(key));
            }
            return Ok(());
        }
        self.key = regedit_key(name);
        match &self.key {
            Some(key) => self.file.operations.push(Operation::CreateKey(key.clone())),
            None => self.ignore(number, line),
        }
        Ok(())
    }

    fn value(&mut self, number: usize, line: &str, name: String, rest: &'a str) {
        let Some(data) = rest.trim_start_matches(BLANKS).strip_prefix('=') else {
            self.ignore(number, line);
            return;
        };
        let data = data.trim_matches(BLANKS);
        if let Some(after) = data.strip_prefix('-') {
            if !is_end(after) {
                self.ignore(number, line);
            } else if let Some(key) = self.key.clone() {
                self.file
                    .operations
                    .push(Operation::DeleteValue { key, name });
            }
            return;
        }
        let value = if let Some(text) = data.strip_prefix('"') {
            unescape(text)
                .filter(|(_, rest)| is_end(rest))
                .map(|(text, _)| Value::String(text))
        } else if let Some(digits) = data.strip_prefix("dword:") {
            dword(digits).map(Value::Dword)
        } else if let Some(bytes) = data.strip_prefix("hex:") {
            self.hex(ValueType::BINARY, bytes)
        } else if let Some(typed) = data.strip_prefix("hex(") {
            hex_type(typed).and_then(|(kind, bytes)| self.hex(kind, bytes))
        } else {
            None
        };
        match (value, self.key.clone()) {
            (Some(value), Some(key)) => {
                self.file
                    .operations
                    .push(Operation::SetValue { key, name, value });
            }
            (Some(_), None) => {}
            (None, _) => self.ignore(number, line),
        }
    }

    fn hex(&mut self, kind: ValueType, first: &'a str) -> Option<Value> {
        let mut data = Vec::new();
        let mut text = first;
        while !text.is_empty() {
            match csv(&mut data, text)? {
                Csv::Done => break,
                Csv::Continued(rest) => {
                    if !is_end(rest) {
                        return None;
                    }
                    text = "";
                    while let Some((number, next)) = self.next_line() {
                        let next = next.trim_start_matches(BLANKS);
                        if is_end(next) {
                            continue;
                        }
                        if !next.starts_with(|character: char| character.is_ascii_hexdigit()) {
                            self.ignore(number, next);
                            return None;
                        }
                        text = next;
                        break;
                    }
                }
            }
        }
        if !data.is_empty()
            && matches!(
                kind,
                ValueType::SZ | ValueType::EXPAND_SZ | ValueType::MULTI_SZ
            )
        {
            data = self.terminated_string(data);
        }
        Some(Value::from_data(kind, data))
    }

    fn terminated_string(&self, mut data: Vec<u8>) -> Vec<u8> {
        if self.unicode {
            data.truncate(data.len() & !1);
            if data.len() < 2 || data[data.len() - 2..] != [0, 0] {
                data.extend_from_slice(&[0, 0]);
            }
            return data;
        }
        if data.last() != Some(&0) {
            data.push(0);
        }
        let (text, _) = self.encoding.decode_without_bom_handling(&data);
        to_bytes(text.encode_utf16())
    }
}

fn regedit_key(name: &str) -> Option<KeyPath> {
    RootKey::ALL.into_iter().find_map(|root| {
        let length = root.name().len();
        let matches = name
            .get(..length)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(root.name()));
        let path = name.get(length..)?;
        (matches && (path.is_empty() || path.starts_with('\\'))).then(|| KeyPath::new(root, path))
    })
}

fn is_end(text: &str) -> bool {
    let text = text.trim_start_matches(BLANKS);
    text.is_empty() || text.starts_with(';')
}

fn unescape(text: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut characters = text.char_indices();
    while let Some((index, character)) = characters.next() {
        match character {
            '\\' => match characters.next() {
                Some((_, 'n')) => out.push('\n'),
                Some((_, 'r')) => out.push('\r'),
                Some((_, '0')) | None => return None,
                Some((_, other)) => out.push(other),
            },
            '"' => return Some((out, &text[index + 1..])),
            _ => out.push(character),
        }
    }
    None
}

fn dword(text: &str) -> Option<u32> {
    let text = text.trim_start_matches(BLANKS);
    if text.is_empty() {
        return None;
    }
    let digits = text.chars().take_while(char::is_ascii_hexdigit).count();
    if digits > MAX_DWORD_DIGITS || !is_end(&text[digits..]) {
        return None;
    }
    Some(u32::from_str_radix(&text[..digits], 16).unwrap_or(0))
}

fn hex_type(text: &str) -> Option<(ValueType, &str)> {
    if text.is_empty()
        || text
            .chars()
            .nth(1)
            .is_some_and(|second| second.eq_ignore_ascii_case(&'x'))
    {
        return None;
    }
    let (number, consumed) = unsigned(text);
    let kind = u32::try_from(number?).ok()?;
    let bytes = text[consumed..].strip_prefix("):")?;
    Some((ValueType(kind), bytes))
}

fn csv<'t>(data: &mut Vec<u8>, mut text: &'t str) -> Option<Csv<'t>> {
    while !text.is_empty() {
        let (number, consumed) = unsigned(text);
        if consumed == 0 {
            let end = text.trim_start_matches(BLANKS);
            if let Some(rest) = end.strip_prefix('\\') {
                return Some(Csv::Continued(rest));
            }
            return end.starts_with(';').then_some(Csv::Done);
        }
        data.push(u8::try_from(number?).ok()?);
        let end = &text[consumed..];
        if !end.is_empty() && !end.starts_with(',') {
            return is_end(end).then_some(Csv::Done);
        }
        text = end.strip_prefix(',').unwrap_or(end);
    }
    Some(Csv::Done)
}

fn unsigned(text: &str) -> (Option<u64>, usize) {
    let trimmed = text.trim_start();
    let mut position = text.len() - trimmed.len();
    let negative = text[position..].starts_with('-');
    if text[position..].starts_with(['+', '-']) {
        position += 1;
    }
    let rest = &text[position..];
    if (rest.starts_with("0x") || rest.starts_with("0X"))
        && rest[2..].starts_with(|character: char| character.is_ascii_hexdigit())
    {
        position += 2;
    }
    let digits = text[position..]
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .count();
    if digits == 0 {
        return (Some(0), 0);
    }
    let number = text[position..position + digits]
        .chars()
        .filter_map(|character| character.to_digit(16))
        .try_fold(0_u64, |number, digit| {
            number
                .checked_mul(16)
                .and_then(|number| number.checked_add(u64::from(digit)))
                .filter(|&number| number <= u64::from(u32::MAX))
        });
    let number = match number {
        Some(0) => Some(0),
        Some(_) if negative => None,
        other => other,
    };
    (number, position + digits)
}

fn split_lines(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' | b'\n' => {
                lines.push(&text[start..index]);
                index += if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
                start = index;
            }
            _ => index += 1,
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}
