use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::digest::Digest;
use crate::key::Key;
use crate::reference::Selection;

/// Someone's decision that one finding of a check is fine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub check: Key,
    pub subjects: BTreeSet<Selection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outfit: Option<Key>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<Key>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<Key>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth: Option<f32>,
    pub reason: String,
    /// The hash of the subjects' geometry when the decision was made.
    pub basis: Digest,
}

impl Approval {
    pub(crate) fn place(
        &self,
    ) -> (
        &Key,
        &BTreeSet<Selection>,
        Option<&Key>,
        Option<&Key>,
        Option<&Key>,
    ) {
        (
            &self.check,
            &self.subjects,
            self.outfit.as_ref(),
            self.pose.as_ref(),
            self.level.as_ref(),
        )
    }
}
