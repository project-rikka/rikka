use std::cmp::Ordering;
use std::fmt;

use rikka_model_core::PartSlot;
use serde::{Deserialize, Serialize};

use crate::key::Key;

const BODY: &str = "body";

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("\"{0}\" is not a {1}")]
pub struct InvalidReference(pub String, pub &'static str);

/// Who holds a part, a material or an image.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Owner {
    #[default]
    Body,
    Outfit(Key),
}

impl Owner {
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Body => BODY,
            Self::Outfit(key) => key.as_str(),
        }
    }

    #[must_use]
    pub fn outfit(&self) -> Option<&Key> {
        match self {
            Self::Body => None,
            Self::Outfit(key) => Some(key),
        }
    }

    #[must_use]
    pub fn is_reserved(outfit: &Key) -> bool {
        outfit.as_str() == BODY
    }

    fn parse(text: &str) -> Option<Owner> {
        match text {
            BODY => Some(Self::Body),
            _ => Key::new(text).ok().map(Self::Outfit),
        }
    }
}

impl From<Key> for Owner {
    fn from(key: Key) -> Owner {
        match Owner::is_reserved(&key) {
            true => Self::Body,
            false => Self::Outfit(key),
        }
    }
}

/// A part, written `body/face` or `uniform/skirt`.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PartRef {
    pub owner: Owner,
    pub part: Key,
}

impl PartRef {
    #[must_use]
    pub fn new(owner: Owner, part: Key) -> PartRef {
        PartRef { owner, part }
    }

    /// The element `key` of this part.
    #[must_use]
    pub fn element(&self, key: Key) -> ElementRef {
        ElementRef {
            scope: Scope::Part(self.clone()),
            key,
        }
    }

    fn parse(text: &str) -> Option<PartRef> {
        let (owner, part) = text.split_once('/')?;
        Some(PartRef {
            owner: Owner::parse(owner)?,
            part: Key::new(part).ok()?,
        })
    }
}

/// Where the key of an [`ElementRef`] is looked up.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    Local,
    Owner(Owner),
    Part(PartRef),
}

/// A bone, morph, material, slot or other element: `#sleeve`, `body#hips`, `uniform/skirt#front`.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ElementRef {
    pub scope: Scope,
    pub key: Key,
}

impl ElementRef {
    #[must_use]
    pub fn local(key: Key) -> ElementRef {
        ElementRef {
            scope: Scope::Local,
            key,
        }
    }

    #[must_use]
    pub fn owned(owner: Owner, key: Key) -> ElementRef {
        ElementRef {
            scope: Scope::Owner(owner),
            key,
        }
    }

    #[must_use]
    pub fn body(key: Key) -> ElementRef {
        ElementRef::owned(Owner::Body, key)
    }

    /// Who holds what this names, for a full name of something that is not in a part.
    #[must_use]
    pub fn owner(&self) -> Option<&Owner> {
        match &self.scope {
            Scope::Owner(owner) => Some(owner),
            Scope::Local | Scope::Part(_) => None,
        }
    }

    /// Reads a reference the way people write it: in full, or only the key of something that
    /// `owner` holds.
    pub fn named(text: &str, owner: &Owner) -> Result<ElementRef, InvalidReference> {
        let reference = match text.contains('#') {
            true => ElementRef::parse(text),
            false => Key::new(text).ok().map(ElementRef::local),
        };
        reference
            .map(|reference| reference.resolved(&Scope::Owner(owner.clone())))
            .ok_or_else(|| InvalidReference(text.to_owned(), <ElementRef as Text>::WHAT))
    }

    /// This reference as seen from outside the document whose elements are at `home`.
    #[must_use]
    pub fn resolved(&self, home: &Scope) -> ElementRef {
        match &self.scope {
            Scope::Local => ElementRef {
                scope: home.clone(),
                key: self.key.clone(),
            },
            _ => self.clone(),
        }
    }

    fn parse(text: &str) -> Option<ElementRef> {
        let (scope, key) = text.split_once('#')?;
        Some(ElementRef {
            scope: match scope {
                "" => Scope::Local,
                scope if scope.contains('/') => Scope::Part(PartRef::parse(scope)?),
                scope => Scope::Owner(Owner::parse(scope)?),
            },
            key: Key::new(key).ok()?,
        })
    }
}

/// Which parts a [`Selection`] means.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Selected {
    Local,
    Part(PartRef),
    /// Whatever part of this kind is worn.
    Slot(PartSlot),
}

/// A part or a region of one: `#hem`, `body/torso#chest`, `@hair`, `@hair#under-hat`.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Selection {
    pub selected: Selected,
    pub region: Option<Key>,
}

impl Selection {
    fn parse(text: &str) -> Option<Selection> {
        let (selected, region) = match text.split_once('#') {
            Some((selected, region)) => (selected, Some(Key::new(region).ok()?)),
            None => (text, None),
        };
        Some(Selection {
            selected: match selected.strip_prefix('@') {
                Some(slot) => Selected::Slot(PartSlot::from_id(slot)?),
                None if selected.is_empty() && region.is_some() => Selected::Local,
                None => Selected::Part(PartRef::parse(selected)?),
            },
            region,
        })
    }
}

trait Text {
    const WHAT: &'static str;

    fn pieces(&self) -> [&str; 6];
}

impl Text for PartRef {
    const WHAT: &'static str = "part";

    fn pieces(&self) -> [&str; 6] {
        [self.owner.as_str(), "/", self.part.as_str(), "", "", ""]
    }
}

impl Text for ElementRef {
    const WHAT: &'static str = "reference to an element";

    fn pieces(&self) -> [&str; 6] {
        let key = self.key.as_str();
        match &self.scope {
            Scope::Local => ["#", key, "", "", "", ""],
            Scope::Owner(owner) => [owner.as_str(), "#", key, "", "", ""],
            Scope::Part(part) => [part.owner.as_str(), "/", part.part.as_str(), "#", key, ""],
        }
    }
}

impl Text for Selection {
    const WHAT: &'static str = "part or region";

    fn pieces(&self) -> [&str; 6] {
        let (mark, region) = match &self.region {
            Some(region) => ("#", region.as_str()),
            None => ("", ""),
        };
        match &self.selected {
            Selected::Local => [mark, region, "", "", "", ""],
            Selected::Part(part) => [
                part.owner.as_str(),
                "/",
                part.part.as_str(),
                mark,
                region,
                "",
            ],
            Selected::Slot(slot) => ["@", slot.id(), mark, region, "", ""],
        }
    }
}

macro_rules! textual {
    ($($name:ident),*) => {$(
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.pieces().iter().try_for_each(|piece| f.write_str(piece))
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{self}")
            }
        }

        impl Ord for $name {
            fn cmp(&self, other: &$name) -> Ordering {
                let bytes = |pieces: [&str; 6]| pieces.concat();
                bytes(self.pieces()).cmp(&bytes(other.pieces()))
            }
        }

        impl PartialOrd for $name {
            fn partial_cmp(&self, other: &$name) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        impl std::str::FromStr for $name {
            type Err = InvalidReference;

            fn from_str(text: &str) -> Result<$name, InvalidReference> {
                $name::parse(text)
                    .ok_or_else(|| InvalidReference(text.to_owned(), <$name as Text>::WHAT))
            }
        }

        impl TryFrom<String> for $name {
            type Error = InvalidReference;

            fn try_from(text: String) -> Result<$name, InvalidReference> {
                text.parse()
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> String {
                value.to_string()
            }
        }
    )*};
}

textual!(PartRef, ElementRef, Selection);
