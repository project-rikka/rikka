use std::borrow::Borrow;
use std::sync::Arc;

use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};

const LONGEST: usize = 64;
const DEVICE_NAMES: [&str; 4] = ["con", "prn", "aux", "nul"];
const NUMBERED_DEVICE_NAMES: [&str; 2] = ["com", "lpt"];

/// The name other parts of a document use for an element. Renaming what people see never
/// touches it.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Key(Arc<str>);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("\"{0}\" is not a key: use a-z, 0-9 and -, up to 64 characters, no device name")]
pub struct InvalidKey(pub String);

impl Key {
    pub fn new(text: impl AsRef<str>) -> Result<Key, InvalidKey> {
        let text = text.as_ref();
        match is_key(text) {
            true => Ok(Key(text.into())),
            false => Err(InvalidKey(text.to_owned())),
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_key(text: &str) -> bool {
    let numbered = |stem: &&str| {
        text.strip_prefix(*stem)
            .is_some_and(|rest| rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit())
    };
    text.len() <= LONGEST
        && text
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !DEVICE_NAMES.contains(&text)
        && !NUMBERED_DEVICE_NAMES.iter().any(numbered)
}

impl TryFrom<String> for Key {
    type Error = InvalidKey;

    fn try_from(text: String) -> Result<Key, InvalidKey> {
        Key::new(text)
    }
}

impl From<Key> for String {
    fn from(key: Key) -> String {
        key.0.as_ref().to_owned()
    }
}

impl Borrow<str> for Key {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", &*self.0)
    }
}

/// Turns names from other formats into keys that stay unique among those it gave out.
#[derive(Clone, Debug, Default)]
pub struct KeyMaker {
    taken: FxHashSet<Key>,
}

impl KeyMaker {
    #[must_use]
    pub fn new() -> KeyMaker {
        KeyMaker::default()
    }

    #[must_use]
    pub fn with_taken<'a>(taken: impl IntoIterator<Item = &'a Key>) -> KeyMaker {
        KeyMaker {
            taken: taken.into_iter().cloned().collect(),
        }
    }

    /// Makes a key from `name`, or from `fallback` when the name leaves no usable character.
    pub fn make(&mut self, name: &str, fallback: &str) -> Key {
        let base = [slug(name), slug(fallback)]
            .into_iter()
            .find(|slug| !slug.is_empty())
            .unwrap_or_else(|| "item".to_owned());
        let mut number = 1usize;
        loop {
            let suffix = match number {
                1 => String::new(),
                number => format!("-{number}"),
            };
            let kept = base.len().min(LONGEST - suffix.len());
            let candidate = format!("{}{suffix}", base[..kept].trim_end_matches('-'));
            if let Ok(key) = Key::new(&candidate)
                && self.taken.insert(key.clone())
            {
                return key;
            }
            number += 1;
        }
    }
}

fn slug(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    let mut previous = ' ';
    for character in name.chars() {
        let starts_word = character.is_ascii_uppercase() && previous.is_ascii_lowercase();
        if (starts_word || !character.is_ascii_alphanumeric())
            && !slug.is_empty()
            && !slug.ends_with('-')
        {
            slug.push('-');
        }
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
        }
        previous = character;
    }
    slug.truncate(slug.trim_end_matches('-').len());
    slug
}
