use crate::take::Take;

impl Take {
    #[must_use]
    pub fn moves_like(&self, other: &Take) -> bool {
        let same_body = match (&self.human, &other.human) {
            (Some(one), Some(two)) => one.parts().changed_from(two.parts()).is_none(),
            (one, two) => one.is_none() && two.is_none(),
        };
        same_body
            && self.bones.changed_from(&other.bones).is_none()
            && self.switches.changed_from(&other.switches).is_none()
    }

    #[must_use]
    pub fn moving_like(&self, other: &Take) -> Take {
        let mut human = other.human.clone();
        if let (Some(human), Some(own)) = (&mut human, &self.human) {
            human.settings = own.settings.clone();
        }
        Take {
            human,
            bones: other.bones.clone(),
            switches: other.switches.clone(),
            ..self.clone()
        }
    }

    #[must_use]
    pub fn changed_from(&self, before: &Take) -> Option<u32> {
        let human = match (&self.human, &before.human) {
            (Some(now), Some(then)) => now.dirty_since(then).map(|dirty| dirty.start),
            (None, None) => None,
            _ => Some(0),
        };
        [
            human,
            self.bones.changed_from(&before.bones),
            self.switches.changed_from(&before.switches),
            self.outside_parents.changed_from(&before.outside_parents),
            self.morphs.changed_from(&before.morphs),
            self.holds.changed_since(&before.holds),
        ]
        .into_iter()
        .flatten()
        .min()
    }
}
