use rikka_proton_api::wire_enum;
use serde::{Deserialize, Serialize};

use crate::identifier::LabelId;
use crate::system_label::SystemLabel;

wire_enum! {
    #[non_exhaustive]
    pub enum LabelType: default Label {
        Label = 1,
        ContactGroup = 2,
        Folder = 3,
        System = 4,
    }
}

impl LabelType {
    #[must_use]
    pub fn all() -> &'static [LabelType] {
        const KINDS: [LabelType; 4] = [
            LabelType::Label,
            LabelType::ContactGroup,
            LabelType::Folder,
            LabelType::System,
        ];

        &KINDS
    }

    #[must_use]
    pub fn number(self) -> i32 {
        i32::from(self)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Label {
    #[serde(rename = "ID", default)]
    pub id: LabelId,
    #[serde(rename = "ParentID", default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<LabelId>,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default)]
    pub color: String,
    #[serde(rename = "Type", default)]
    pub kind: LabelType,
    #[serde(default)]
    pub order: i32,
    #[serde(default, with = "rikka_proton_api::flag")]
    pub notify: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    pub display: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    pub sticky: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    pub expanded: bool,
}

impl Label {
    #[must_use]
    pub fn system(&self) -> Option<SystemLabel> {
        match self.kind {
            LabelType::System => self.id.as_system(),
            _ => None,
        }
    }
}
