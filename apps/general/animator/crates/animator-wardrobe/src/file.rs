use std::collections::{BTreeMap, BTreeSet};

use animator_track::Tracks;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::outfit::{Outfit, ShownKey};
use rikka_model_core::PartSlot;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShownKeyFile {
    material: String,
    frame: u32,
    shown: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutfitFile {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    hidden: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    slots: BTreeMap<String, PartSlot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    keys: Vec<ShownKeyFile>,
}

impl OutfitFile {
    #[must_use]
    pub fn from_outfit(outfit: &Outfit) -> Self {
        Self {
            hidden: outfit.hidden().map(str::to_owned).collect(),
            slots: outfit
                .assignments()
                .map(|(material, slot)| (material.to_owned(), slot))
                .collect(),
            keys: outfit
                .keys
                .all_keys()
                .map(|key| ShownKeyFile {
                    material: key.material.clone(),
                    frame: key.frame,
                    shown: key.shown,
                })
                .collect(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hidden.is_empty() && self.slots.is_empty() && self.keys.is_empty()
    }

    pub fn outfit(self) -> Result<Outfit> {
        if self
            .hidden
            .iter()
            .chain(self.slots.keys())
            .chain(self.keys.iter().map(|key| &key.material))
            .any(|material| material.trim().is_empty())
        {
            return Err(Error::Unnamed);
        }
        let mut keys = Tracks::default();
        for key in self.keys {
            if let Some(repeated) = keys.insert(ShownKey {
                material: key.material,
                frame: key.frame,
                shown: key.shown,
            }) {
                return Err(Error::Repeated {
                    material: repeated.material,
                    frame: repeated.frame,
                });
            }
        }
        Ok(Outfit::new(keys, self.hidden, self.slots))
    }
}
