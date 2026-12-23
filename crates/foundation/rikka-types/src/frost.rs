#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LuminanceBound {
    AtLeast(f32),
    AtMost(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct Frost {
    bound: LuminanceBound,
    saturation: f32,
}

impl Frost {
    pub const BLUR_RADIUS: f32 = 96.0;

    pub fn new(bound: LuminanceBound) -> Frost {
        Frost {
            bound: match bound {
                LuminanceBound::AtLeast(luminance) => {
                    LuminanceBound::AtLeast(luminance.clamp(0.0, 1.0))
                }
                LuminanceBound::AtMost(luminance) => {
                    LuminanceBound::AtMost(luminance.clamp(0.0, 1.0))
                }
            },
            saturation: 1.0,
        }
    }

    pub fn with_saturation(mut self, saturation: f32) -> Frost {
        self.saturation = saturation.max(0.0);
        self
    }

    #[must_use]
    pub fn bound(self) -> LuminanceBound {
        self.bound
    }

    #[must_use]
    pub fn saturation(self) -> f32 {
        self.saturation
    }
}
