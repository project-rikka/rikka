//! The bodies new figures start from.
//!
//! They were made in VRoid Studio and given to everyone by pixiv Inc. under CC0.
//! `cargo xtask modeler-bodies` makes them again from the published samples.

use rikka_rk3d::{Document, ModelId};

/// A body without hair or clothes, rigged, with a face that speaks and blinks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Body {
    Female,
    Male,
}

impl Body {
    fn bytes(self) -> &'static [u8] {
        match self {
            Body::Female => include_bytes!("../bodies/female.rk3d"),
            Body::Male => include_bytes!("../bodies/male.rk3d"),
        }
    }

    /// A new model of its own that starts as this body.
    pub fn figure(self, name: impl Into<String>) -> rikka_rk3d::Result<Document> {
        let mut document = Document::from_bytes(self.bytes())?.document;
        if let Ok(id) = ModelId::random() {
            document.info.id = id;
        }
        document.info.name = name.into();
        Ok(document)
    }
}
