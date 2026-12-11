use serde::{Deserialize, Serialize};

use crate::cut::{Cut, CutKey};
use crate::error::{Error, Result};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CutFile {
    frame: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    item: Option<String>,
}

impl CutFile {
    pub(super) fn from_key(key: &CutKey) -> Self {
        Self {
            frame: key.frame,
            item: key.cut.item().map(str::to_owned),
        }
    }

    pub(super) fn key(&self) -> Result<CutKey> {
        let cut = match &self.item {
            None => Cut::Scene,
            Some(name) if name.trim().is_empty() => {
                return Err(Error::Unnamed {
                    track: CutKey::TRACK.to_owned(),
                    frame: self.frame,
                });
            }
            Some(name) => Cut::Item(name.clone()),
        };
        Ok(CutKey {
            frame: self.frame,
            cut,
        })
    }

    pub(super) fn track() -> String {
        CutKey::TRACK.to_owned()
    }
}
