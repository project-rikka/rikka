use animator_track::Keyframe;
use rikka_keyframe::Framed;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Anchor {
    pub figure: String,
    pub bone: String,
}

impl Anchor {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        !self.figure.trim().is_empty() && !self.bone.trim().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemAnchor {
    pub item: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bone: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Holder {
    Figure(Anchor),
    Item(ItemAnchor),
}

impl Holder {
    #[must_use]
    pub fn item(name: impl Into<String>, bone: Option<String>) -> Self {
        Self::Item(ItemAnchor {
            item: name.into(),
            bone,
        })
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Figure(anchor) => anchor.is_valid(),
            Self::Item(anchor) => {
                !anchor.item.trim().is_empty()
                    && anchor
                        .bone
                        .as_ref()
                        .is_none_or(|bone| !bone.trim().is_empty())
            }
        }
    }

    pub fn rename_item(&mut self, from: &str, to: &str) -> bool {
        match self {
            Self::Item(anchor) if anchor.item == from => {
                to.clone_into(&mut anchor.item);
                true
            }
            _ => false,
        }
    }

    #[must_use]
    pub fn item_name(&self) -> Option<&str> {
        match self {
            Self::Item(anchor) => Some(&anchor.item),
            Self::Figure(_) => None,
        }
    }

    #[must_use]
    pub fn bone(&self) -> Option<&str> {
        match self {
            Self::Figure(anchor) => Some(&anchor.bone),
            Self::Item(anchor) => anchor.bone.as_deref(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnchorKey {
    pub frame: u32,
    pub anchor: Option<Holder>,
}

impl Framed for AnchorKey {
    type Frame = u32;

    fn frame(&self) -> u32 {
        self.frame
    }
}

impl Keyframe for AnchorKey {
    type Id = ();

    fn id(&self) -> &() {
        &()
    }

    fn at_frame(self, frame: u32) -> Self {
        Self { frame, ..self }
    }
}
