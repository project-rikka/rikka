use animator_body::Panel;
use animator_cast::BoneTool;

use crate::vocabulary::{KeyRange, PANELS, Section, Tracking};

#[derive(Clone, Debug, PartialEq)]
pub struct MmdControls {
    pub tool: BoneTool,
    pub physics_keys: bool,
    pub folded: Vec<Section>,
    pub range: KeyRange,
    pub range_from: u32,
    pub range_to: u32,
    pub auto_curve: bool,
    pub facial: [Option<String>; PANELS.len()],
    pub ik: Option<String>,
    pub tracking: Option<Tracking>,
}

impl Default for MmdControls {
    fn default() -> Self {
        Self {
            tool: BoneTool::default(),
            physics_keys: true,
            folded: Vec::new(),
            range: KeyRange::All,
            range_from: 0,
            range_to: 0,
            auto_curve: true,
            facial: Default::default(),
            ik: None,
            tracking: None,
        }
    }
}

impl MmdControls {
    pub fn is_folded(&self, section: Section) -> bool {
        self.folded.contains(&section)
    }

    pub fn fold(&mut self, section: Section, folded: bool) {
        self.folded.retain(|held| *held != section);
        if folded {
            self.folded.push(section);
        }
    }

    pub fn facial(&self, panel: Panel) -> Option<&str> {
        let at = PANELS.iter().position(|held| *held == panel)?;
        self.facial[at].as_deref()
    }

    pub fn choose_facial(&mut self, panel: Panel, morph: String) {
        if let Some(at) = PANELS.iter().position(|held| *held == panel) {
            self.facial[at] = Some(morph);
        }
    }
}
