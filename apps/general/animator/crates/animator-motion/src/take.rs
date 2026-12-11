use animator_body::{HumanPose, MorphWeights};
use animator_hold::Holds;
use animator_track::Tracks;
use animator_wardrobe::Outfit;
use rikka_mmd::{VmdBoneFrame, VmdPropertyFrame};

use crate::morphs::Morphs;
use crate::motion::HumanMotion;
use crate::outside::{self, OutsideParent, OutsideParentKey, ParentSubject};
use crate::part::Part;
use crate::sample::PoseSample;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Take {
    pub human: Option<HumanMotion>,
    pub bones: Tracks<VmdBoneFrame>,
    pub switches: Tracks<VmdPropertyFrame>,
    pub outside_parents: Tracks<OutsideParentKey>,
    pub morphs: Morphs,
    pub holds: Holds,
    pub outfit: Outfit,
}

impl Take {
    #[must_use]
    pub fn last_frame(&self) -> u32 {
        let human = self.human.as_ref().map_or(0, HumanMotion::last_frame);
        [
            self.bones.last_frame(),
            self.switches.last_frame(),
            self.outside_parents.last_frame(),
            self.morphs.last_frame(),
            self.outfit.last_frame(),
        ]
        .into_iter()
        .flatten()
        .fold(human.max(self.holds.last_frame()), u32::max)
    }

    #[must_use]
    pub fn is_still(&self) -> bool {
        self.human.as_ref().is_none_or(HumanMotion::is_empty)
            && self.bones.is_empty()
            && self.switches.is_empty()
            && self.outside_parents.is_empty()
            && self.morphs.is_empty()
            && self.holds.is_empty()
            && self.outfit.keys.is_empty()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.is_still() && self.outfit.is_undressed()
    }

    #[must_use]
    pub fn replacing(&self, standing: &Take) -> Take {
        match self.outfit.is_empty() {
            true => Take {
                outfit: standing.outfit.dressing(),
                ..self.clone()
            },
            false => self.clone(),
        }
    }

    pub fn physics_off_at(&self, frame: u32) -> impl Iterator<Item = &str> {
        self.bones
            .keyed()
            .filter(move |bone| {
                self.bones
                    .at_or_before(bone.as_str(), frame)
                    .is_some_and(|key| key.physics_off)
            })
            .map(String::as_str)
    }

    #[must_use]
    pub fn outside_parent_at(&self, subject: &ParentSubject, frame: f32) -> &OutsideParent {
        outside::held_at(&self.outside_parents, subject, frame)
    }

    pub fn outside_parents_at(
        &self,
        frame: f32,
    ) -> impl Iterator<Item = (&ParentSubject, &OutsideParent)> {
        self.outside_parents
            .keyed()
            .map(move |subject| (subject, self.outside_parent_at(subject, frame)))
            .filter(|(_, parent)| parent.is_set())
    }

    #[must_use]
    pub fn sample(&self, frame: f32, rest: &HumanPose) -> PoseSample {
        match &self.human {
            Some(human) => human.sample(frame, rest),
            None => PoseSample::resting(rest),
        }
    }

    #[must_use]
    pub fn morph_weight(&self, morph: &str, frame: f32) -> f32 {
        self.morphs.value_at(morph, frame).unwrap_or(0.0)
    }

    #[must_use]
    pub fn morph_weights(&self, frame: f32) -> MorphWeights {
        self.morphs
            .keyed()
            .map(|morph| (morph.clone(), self.morph_weight(morph, frame)))
            .collect()
    }

    pub fn merge(&mut self, other: Take) {
        self.bones.merge(other.bones);
        self.switches.merge(other.switches);
        self.outside_parents.merge(other.outside_parents);
        self.morphs.merge(other.morphs);
        self.outfit.merge(other.outfit);
        for hold in other.holds.iter() {
            self.holds.lay(hold.clone());
        }
        let Some(incoming) = other.human else {
            return;
        };
        let Some(human) = &mut self.human else {
            self.human = Some(incoming);
            return;
        };
        for part in Part::ALL {
            for key in incoming.parts().keys(&part) {
                human.insert(key.clone());
            }
        }
    }
}
