use crate::ids::{CONTENT, SPLIT};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Corruption {
    #[default]
    None,
    Passphrase,
    Block,
    Manifest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    OwnDraft,
    ForeignDraft,
}

#[derive(Debug, Clone)]
pub struct Shape {
    pub(crate) seeded: bool,
    pub(crate) corruption: Corruption,
    pub(crate) blocks: Vec<Vec<u8>>,
    pub(crate) slow_blocks: bool,
    pub(crate) conflict: Option<Conflict>,
}

impl Shape {
    #[must_use]
    pub fn empty() -> Shape {
        Shape {
            seeded: false,
            corruption: Corruption::None,
            blocks: Vec::new(),
            slow_blocks: false,
            conflict: None,
        }
    }

    #[must_use]
    pub fn new() -> Shape {
        Shape {
            seeded: true,
            blocks: vec![CONTENT[..SPLIT].to_vec(), CONTENT[SPLIT..].to_vec()],
            ..Shape::empty()
        }
    }

    #[must_use]
    pub fn corrupted(mut self, corruption: Corruption) -> Shape {
        self.corruption = corruption;
        self
    }

    #[must_use]
    pub fn blocks(mut self, blocks: Vec<Vec<u8>>) -> Shape {
        self.blocks = blocks;
        self
    }

    #[must_use]
    pub fn slow_blocks(mut self) -> Shape {
        self.slow_blocks = true;
        self
    }

    #[must_use]
    pub fn conflict(mut self, conflict: Conflict) -> Shape {
        self.conflict = Some(conflict);
        self
    }
}

impl Default for Shape {
    fn default() -> Shape {
        Shape::new()
    }
}
