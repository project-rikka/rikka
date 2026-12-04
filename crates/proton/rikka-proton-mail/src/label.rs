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
    id: LabelId,
    #[serde(rename = "ParentID", default, skip_serializing_if = "Option::is_none")]
    parent_id: Option<LabelId>,
    #[serde(default)]
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(default)]
    color: String,
    #[serde(rename = "Type", default)]
    kind: LabelType,
    #[serde(default)]
    order: i32,
    #[serde(default, with = "rikka_proton_api::flag")]
    notify: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    display: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    sticky: bool,
    #[serde(default, with = "rikka_proton_api::flag")]
    expanded: bool,
}

impl Label {
    #[must_use]
    pub fn id(&self) -> &LabelId {
        &self.id
    }

    #[must_use]
    pub fn parent_id(&self) -> Option<&LabelId> {
        self.parent_id.as_ref()
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    #[must_use]
    pub fn color(&self) -> &str {
        &self.color
    }

    #[must_use]
    pub fn kind(&self) -> LabelType {
        self.kind
    }

    #[must_use]
    pub fn order(&self) -> i32 {
        self.order
    }

    #[must_use]
    pub fn notifies(&self) -> bool {
        self.notify
    }

    #[must_use]
    pub fn system(&self) -> Option<SystemLabel> {
        match self.kind {
            LabelType::System => self.id.as_system(),
            _ => None,
        }
    }
}
