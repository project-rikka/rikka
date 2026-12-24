use std::collections::{BTreeMap, BTreeSet};

use animator_track::{Keyframe, Tracks};
use rikka_keyframe::Framed;

use rikka_model_core::PartSlot;

const FRAME_SLACK: f32 = 1e-3;

fn whole_frame(frame: f32) -> u32 {
    (frame + FRAME_SLACK).max(0.0).floor() as u32
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShownKey {
    pub material: String,
    pub frame: u32,
    pub shown: bool,
}

impl ShownKey {
    pub fn for_materials(
        materials: &[String],
        frame: u32,
        shown: impl Fn(&str) -> bool,
    ) -> impl Iterator<Item = ShownKey> {
        materials.iter().map(move |material| ShownKey {
            material: material.clone(),
            frame,
            shown: shown(material),
        })
    }
}

impl Framed for ShownKey {
    type Frame = u32;

    fn frame(&self) -> u32 {
        self.frame
    }
}

impl Keyframe for ShownKey {
    type Id = String;

    fn id(&self) -> &String {
        &self.material
    }

    fn at_frame(self, frame: u32) -> Self {
        Self { frame, ..self }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outfit {
    pub keys: Tracks<ShownKey>,
    hidden: BTreeSet<String>,
    slots: BTreeMap<String, PartSlot>,
}

impl Outfit {
    #[must_use]
    pub fn new(
        keys: Tracks<ShownKey>,
        hidden: BTreeSet<String>,
        slots: BTreeMap<String, PartSlot>,
    ) -> Self {
        Self {
            keys,
            hidden,
            slots,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty() && self.is_undressed()
    }

    #[must_use]
    pub fn is_undressed(&self) -> bool {
        self.hidden.is_empty() && self.slots.is_empty()
    }

    #[must_use]
    pub fn is_shown(&self, material: &str, frame: f32) -> bool {
        self.keys
            .at_or_before(material, whole_frame(frame))
            .map_or_else(|| self.rests_shown(material), |key| key.shown)
    }

    #[must_use]
    pub fn rests_shown(&self, material: &str) -> bool {
        !self.hidden.contains(material)
    }

    pub fn rest(&mut self, material: &str, shown: bool) {
        match shown {
            true => {
                self.hidden.remove(material);
            }
            false => {
                self.hidden.insert(material.to_owned());
            }
        }
    }

    pub fn hidden(&self) -> impl Iterator<Item = &str> {
        self.hidden.iter().map(String::as_str)
    }

    #[must_use]
    pub fn is_keyed(&self, material: &str) -> bool {
        !self.keys.keys(material).is_empty()
    }

    #[must_use]
    pub fn assigned(&self, material: &str) -> Option<PartSlot> {
        self.slots.get(material).copied()
    }

    pub fn assign(&mut self, material: &str, slot: Option<PartSlot>) {
        match slot {
            Some(slot) => {
                self.slots.insert(material.to_owned(), slot);
            }
            None => {
                self.slots.remove(material);
            }
        }
    }

    pub fn assignments(&self) -> impl Iterator<Item = (&str, PartSlot)> {
        self.slots
            .iter()
            .map(|(material, slot)| (material.as_str(), *slot))
    }

    #[must_use]
    pub fn is_absent(&self, material: &str) -> bool {
        let keys = self.keys.keys(material);
        let hidden_from_start = keys.first().map_or(!self.rests_shown(material), |first| {
            first.frame == 0 || !self.rests_shown(material)
        });
        hidden_from_start && keys.iter().all(|key| !key.shown)
    }

    pub fn absent(&self) -> impl Iterator<Item = &str> {
        self.hidden
            .iter()
            .chain(self.keys.keyed())
            .map(String::as_str)
            .filter(|material| self.is_absent(material))
            .collect::<BTreeSet<_>>()
            .into_iter()
    }

    #[must_use]
    pub fn dressing(&self) -> Outfit {
        Self {
            keys: Tracks::default(),
            hidden: self.hidden.clone(),
            slots: self.slots.clone(),
        }
    }

    pub fn merge(&mut self, other: Outfit) {
        self.keys.merge(other.keys);
        self.hidden.extend(other.hidden);
        self.slots.extend(other.slots);
    }

    #[must_use]
    pub fn last_frame(&self) -> Option<u32> {
        self.keys.last_frame()
    }
}
