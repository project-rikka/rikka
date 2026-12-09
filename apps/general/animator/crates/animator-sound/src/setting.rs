use std::ops::RangeInclusive;

use crate::placement::Placement;

macro_rules! settings {
    ($($name:ident: $id:literal, $min:literal..=$max:literal;)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum SoundSetting {
            $($name),+
        }

        impl SoundSetting {
            pub const ALL: &'static [SoundSetting] = &[$(SoundSetting::$name),+];

            #[must_use]
            pub fn id(self) -> &'static str {
                match self {
                    $(SoundSetting::$name => $id),+
                }
            }

            #[must_use]
            pub fn range(self) -> RangeInclusive<f32> {
                match self {
                    $(SoundSetting::$name => $min..=$max),+
                }
            }
        }
    };
}

settings! {
    Volume: "volume", -60.0..=12.0;
    Pan: "pan", -1.0..=1.0;
    Distance: "distance", 0.0..=1000.0;
    X: "x", -1000.0..=1000.0;
    Y: "y", -1000.0..=1000.0;
    Z: "z", -1000.0..=1000.0;
}

impl SoundSetting {
    pub const STEREO: [SoundSetting; 3] = [Self::Volume, Self::Pan, Self::Distance];
    pub const SPATIAL: [SoundSetting; 4] = [Self::Volume, Self::X, Self::Y, Self::Z];
    pub const POSITION: [SoundSetting; 3] = [Self::X, Self::Y, Self::Z];

    #[must_use]
    pub fn named(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|setting| setting.id() == id)
    }

    #[must_use]
    pub fn fits(self, value: f32) -> bool {
        self.range().contains(&value)
    }

    #[must_use]
    pub fn mix(self, from: f32, to: f32, t: f32) -> f32 {
        from + (to - from) * t
    }

    #[must_use]
    pub fn applies_to(self, placement: &Placement) -> bool {
        match placement {
            Placement::Stereo(_) => Self::STEREO.contains(&self),
            Placement::Spatial(_) => Self::SPATIAL.contains(&self),
        }
    }
}
