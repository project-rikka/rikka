use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::data::Data;
use crate::error::{Error, Result};
use crate::escape::{decode_until, encode};

const SIGNATURE: &str = "WINE REGISTRY Version 2";
const SECONDS_1601_TO_1970: u64 = 11_644_473_600;
const TICKS_PER_SECOND: u64 = 10_000_000;

#[derive(Clone, Debug)]
struct Value {
    name: Option<String>,
    raw: String,
    data: Option<Data>,
}

#[derive(Clone, Debug)]
struct Key {
    folded: String,
    lines: Vec<String>,
    values: Vec<Value>,
    trailing: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Hive {
    header: Vec<String>,
    keys: Vec<Key>,
    ends_with_newline: bool,
}

impl Hive {
    pub fn parse(text: &str) -> Result<Hive> {
        let (body, ends_with_newline) = match text.strip_suffix('\n') {
            Some(body) => (body, true),
            None => (text, false),
        };
        let mut lines = body.split('\n').enumerate();
        let mut header = Vec::new();
        let mut keys: Vec<Key> = Vec::new();
        let mut first = true;
        while let Some((index, line)) = lines.next() {
            let number = index + 1;
            if first {
                first = false;
                if line.trim_end() != SIGNATURE {
                    return Err(Error::Foreign);
                }
                header.push(line.to_owned());
                continue;
            }
            if line.starts_with('[') {
                let path = key_path(line).ok_or(Error::Key(number))?;
                keys.push(Key {
                    folded: fold(&path),
                    lines: vec![line.to_owned()],
                    values: Vec::new(),
                    trailing: Vec::new(),
                });
                continue;
            }
            if line.starts_with('"') || line.starts_with("@=") {
                let key = keys.last_mut().ok_or(Error::Orphan(number))?;
                let mut raw = line.to_owned();
                while raw.ends_with('\\') {
                    let Some((_, more)) = lines.next() else {
                        break;
                    };
                    raw.push('\n');
                    raw.push_str(more);
                }
                let (name, rest) = value_name(&raw).ok_or(Error::Value(number))?;
                key.values.push(Value {
                    name,
                    data: Data::parse(rest),
                    raw,
                });
                continue;
            }
            match keys.last_mut() {
                Some(key)
                    if key.values.is_empty()
                        && key.trailing.is_empty()
                        && line.starts_with('#') =>
                {
                    key.lines.push(line.to_owned());
                }
                Some(key) => key.trailing.push(line.to_owned()),
                None => header.push(line.to_owned()),
            }
        }
        if header.is_empty() {
            return Err(Error::Foreign);
        }
        Ok(Hive {
            header,
            keys,
            ends_with_newline,
        })
    }

    #[must_use]
    pub fn value(&self, path: &str, name: Option<&str>) -> Option<&Data> {
        let key = self.key(path)?;
        let folded = name.map(fold);
        key.values
            .iter()
            .find(|value| value.name.as_deref().map(fold) == folded)?
            .data
            .as_ref()
    }

    pub fn set(
        &mut self,
        path: &str,
        name: Option<&str>,
        data: Data,
        now: SystemTime,
    ) -> Result<()> {
        let index = self.key_index_or_insert(path, now)?;
        let key = &mut self.keys[index];
        let folded = name.map(fold);
        let prefix = match name {
            Some(name) => format!("\"{}\"=", encode(name, ['"', '"'])),
            None => "@=".to_owned(),
        };
        let raw = format!("{prefix}{}", data.render(prefix.len()));
        let value = Value {
            name: name.map(str::to_owned),
            raw,
            data: Some(data),
        };
        match key
            .values
            .iter_mut()
            .find(|known| known.name.as_deref().map(fold) == folded)
        {
            Some(known) => *known = value,
            None => key.values.push(value),
        }
        Ok(())
    }

    pub fn remove(&mut self, path: &str, name: Option<&str>) -> bool {
        let folded_path = fold(path);
        let Some(key) = self.keys.iter_mut().find(|key| key.folded == folded_path) else {
            return false;
        };
        let folded = name.map(fold);
        let before = key.values.len();
        key.values
            .retain(|value| value.name.as_deref().map(fold) != folded);
        before != key.values.len()
    }

    fn key(&self, path: &str) -> Option<&Key> {
        let folded = fold(path);
        self.keys.iter().find(|key| key.folded == folded)
    }

    fn key_index_or_insert(&mut self, path: &str, now: SystemTime) -> Result<usize> {
        let path = path.trim_matches('\\');
        if path.is_empty() {
            return Err(Error::EmptyPath);
        }
        let folded = fold(path);
        if let Some(index) = self.keys.iter().position(|key| key.folded == folded) {
            return Ok(index);
        }
        let since_unix = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let ticks = (since_unix + SECONDS_1601_TO_1970) * TICKS_PER_SECOND;
        let escaped: Vec<String> = path
            .split('\\')
            .map(|part| encode(part, ['[', ']']))
            .collect();
        if let Some(last) = self.keys.last_mut()
            && last.trailing.last().is_none_or(|line| !line.is_empty())
        {
            last.trailing.push(String::new());
        } else if self.keys.is_empty() && self.header.last().is_none_or(|line| !line.is_empty()) {
            self.header.push(String::new());
        }
        self.keys.push(Key {
            folded,
            lines: vec![
                format!("[{}] {since_unix}", escaped.join("\\\\")),
                format!("#time={:x}{:08x}", ticks >> 32, ticks & 0xffff_ffff),
            ],
            values: Vec::new(),
            trailing: Vec::new(),
        });
        Ok(self.keys.len() - 1)
    }
}

impl fmt::Display for Hive {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut lines: Vec<&str> = self.header.iter().map(String::as_str).collect();
        for key in &self.keys {
            lines.extend(key.lines.iter().map(String::as_str));
            lines.extend(key.values.iter().map(|value| value.raw.as_str()));
            lines.extend(key.trailing.iter().map(String::as_str));
        }
        formatter.write_str(&lines.join("\n"))?;
        if self.ends_with_newline {
            formatter.write_str("\n")?;
        }
        Ok(())
    }
}

fn fold(text: &str) -> String {
    text.to_lowercase()
}

fn key_path(line: &str) -> Option<String> {
    let inner = &line[1..];
    let decoded = decode_until(inner, ']')?;
    Some(decoded.text)
}

fn value_name(raw: &str) -> Option<(Option<String>, &str)> {
    if let Some(rest) = raw.strip_prefix("@=") {
        return Some((None, rest));
    }
    let quoted = raw.strip_prefix('"')?;
    let decoded = decode_until(quoted, '"')?;
    let rest = quoted[decoded.used..].strip_prefix('=')?;
    Some((Some(decoded.text), rest))
}
