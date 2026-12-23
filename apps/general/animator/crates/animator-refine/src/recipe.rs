use std::ops::RangeInclusive;

/// One adjustable strength of a [`Recipe`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dial {
    /// Removes tremble and single-frame pops.
    Steady,
    /// Sets floating feet on the floor and holds planted ones still.
    Footing,
    /// Keeps joints within the range and the speed of a body.
    Joints,
    /// Lets abrupt and mechanical moves gather and lose speed like a human reach.
    Flow,
    /// Spreads turns over the spine, neck and shoulders.
    Coordination,
    /// Carries the hips over the supporting foot.
    Balance,
    /// Lets the head, forearms, hands and fingers trail the body.
    FollowThrough,
    /// Keeps held poses alive with breath and sway.
    Breath,
    /// Scales how far the motion travels around its average.
    Size,
    /// Scales how sharply the motion accents.
    Snap,
}

impl Dial {
    pub const ALL: [Self; 10] = [
        Self::Steady,
        Self::Footing,
        Self::Joints,
        Self::Flow,
        Self::Coordination,
        Self::Balance,
        Self::FollowThrough,
        Self::Breath,
        Self::Size,
        Self::Snap,
    ];
    pub const REPAIR: [Self; 3] = [Self::Steady, Self::Footing, Self::Joints];
    pub const HUMAN: [Self; 5] = [
        Self::Flow,
        Self::Coordination,
        Self::Balance,
        Self::FollowThrough,
        Self::Breath,
    ];
    pub const STYLE: [Self; 2] = [Self::Size, Self::Snap];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Steady => "steady",
            Self::Footing => "footing",
            Self::Joints => "joints",
            Self::Flow => "flow",
            Self::Coordination => "coordination",
            Self::Balance => "balance",
            Self::FollowThrough => "followThrough",
            Self::Breath => "breath",
            Self::Size => "size",
            Self::Snap => "snap",
        }
    }

    #[must_use]
    pub fn range(self) -> RangeInclusive<f32> {
        match self {
            Self::Size | Self::Snap => 0.0..=2.0,
            _ => 0.0..=1.0,
        }
    }

    /// The value that leaves the motion as it is.
    #[must_use]
    pub fn neutral(self) -> f32 {
        match self {
            Self::Size | Self::Snap => 1.0,
            _ => 0.0,
        }
    }
}

/// A ready-made [`Recipe`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Preset {
    /// Repairs only what is broken.
    Repair,
    #[default]
    Natural,
    Lively,
}

impl Preset {
    pub const ALL: [Self; 3] = [Self::Repair, Self::Natural, Self::Lively];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Repair => "repair",
            Self::Natural => "natural",
            Self::Lively => "lively",
        }
    }

    #[must_use]
    pub fn recipe(self) -> Recipe {
        let strengths: &[(Dial, f32)] = match self {
            Self::Repair => &[
                (Dial::Steady, 1.0),
                (Dial::Footing, 1.0),
                (Dial::Joints, 1.0),
            ],
            Self::Natural => &[
                (Dial::Steady, 0.8),
                (Dial::Footing, 1.0),
                (Dial::Joints, 1.0),
                (Dial::Flow, 0.8),
                (Dial::Coordination, 0.6),
                (Dial::Balance, 0.6),
                (Dial::FollowThrough, 0.5),
                (Dial::Breath, 0.5),
            ],
            Self::Lively => &[
                (Dial::Steady, 0.8),
                (Dial::Footing, 1.0),
                (Dial::Joints, 1.0),
                (Dial::Flow, 1.0),
                (Dial::Coordination, 1.0),
                (Dial::Balance, 0.9),
                (Dial::FollowThrough, 1.0),
                (Dial::Breath, 1.0),
                (Dial::Size, 1.1),
                (Dial::Snap, 1.15),
            ],
        };
        strengths
            .iter()
            .fold(Recipe::neutral(), |recipe, (dial, strength)| {
                recipe.with(*dial, *strength)
            })
            .fitting(true)
    }
}

/// How strongly each aspect of a motion is corrected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    strengths: [f32; Dial::ALL.len()],
    /// Whether limbs are moved out of the body and its clothes.
    pub fits: bool,
}

impl Default for Recipe {
    fn default() -> Self {
        Preset::default().recipe()
    }
}

impl Recipe {
    /// The recipe that changes nothing.
    #[must_use]
    pub fn neutral() -> Self {
        Self {
            strengths: Dial::ALL.map(Dial::neutral),
            fits: false,
        }
    }

    #[must_use]
    pub fn get(&self, dial: Dial) -> f32 {
        self.strengths[dial as usize]
    }

    pub fn set(&mut self, dial: Dial, strength: f32) {
        let range = dial.range();
        self.strengths[dial as usize] = strength.clamp(*range.start(), *range.end());
    }

    #[must_use]
    pub fn with(mut self, dial: Dial, strength: f32) -> Self {
        self.set(dial, strength);
        self
    }

    #[must_use]
    pub fn is_neutral(&self) -> bool {
        *self == Self::neutral()
    }

    #[must_use]
    pub fn fitting(self, fits: bool) -> Self {
        Self { fits, ..self }
    }

    /// The preset this recipe still equals, if any.
    #[must_use]
    pub fn preset(&self) -> Option<Preset> {
        Preset::ALL
            .into_iter()
            .find(|preset| preset.recipe() == *self)
    }
}
