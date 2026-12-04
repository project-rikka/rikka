use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channels {
    Mono,
    Stereo,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StereoMatrix {
    pub left: [f32; 2],
    pub right: [f32; 2],
}

impl StereoMatrix {
    #[must_use]
    pub fn balance(pan: f32, channels: Channels) -> StereoMatrix {
        let pan = pan.clamp(-1.0, 1.0);
        match channels {
            Channels::Mono => {
                let (sin, cos) = ((pan + 1.0) * FRAC_PI_4).sin_cos();
                StereoMatrix {
                    left: [cos, 0.0],
                    right: [sin, 0.0],
                }
            }
            Channels::Stereo if pan < 0.0 => {
                let (sin, cos) = (-pan * FRAC_PI_2).sin_cos();
                StereoMatrix {
                    left: [1.0, sin],
                    right: [0.0, cos],
                }
            }
            Channels::Stereo => {
                let (sin, cos) = (pan * FRAC_PI_2).sin_cos();
                StereoMatrix {
                    left: [cos, 0.0],
                    right: [sin, 1.0],
                }
            }
        }
    }

    #[must_use]
    pub fn equal_power(azimuth: f32) -> StereoMatrix {
        let mut azimuth = azimuth.clamp(-180.0, 180.0);
        if azimuth < -90.0 {
            azimuth = -180.0 - azimuth;
        } else if azimuth > 90.0 {
            azimuth = 180.0 - azimuth;
        }
        let x = (azimuth + 90.0) / 180.0;
        let (sin, cos) = (x * FRAC_PI_2).sin_cos();
        StereoMatrix {
            left: [cos, 0.0],
            right: [sin, 0.0],
        }
    }

    #[must_use]
    pub fn scaled(self, gain: f32) -> StereoMatrix {
        StereoMatrix {
            left: self.left.map(|value| value * gain),
            right: self.right.map(|value| value * gain),
        }
    }

    #[must_use]
    pub fn apply(&self, left: f32, right: f32) -> [f32; 2] {
        [
            self.left[0] * left + self.left[1] * right,
            self.right[0] * left + self.right[1] * right,
        ]
    }
}
