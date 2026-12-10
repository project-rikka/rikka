use crate::animator::Animator;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Affine {
    pub(crate) times: f32,
    pub(crate) plus: f32,
}

impl Affine {
    pub(crate) const SAME: Affine = Affine {
        times: 1.0,
        plus: 0.0,
    };

    pub(crate) fn apply(self, value: f32) -> f32 {
        value * self.times + self.plus
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    Bones,
    Camera,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Numeric {
    pub(crate) reach: Reach,
    pub(crate) position: [f32; 3],
    pub(crate) angles: [f32; 3],
    pub(crate) distance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Correction {
    pub(crate) reach: Reach,
    pub(crate) position: [Affine; 3],
    pub(crate) angles: [Affine; 3],
    pub(crate) distance: Affine,
    pub(crate) fov: Affine,
}

impl Correction {
    pub(crate) fn new(reach: Reach) -> Self {
        Self {
            reach,
            position: [Affine::SAME; 3],
            angles: [Affine::SAME; 3],
            distance: Affine::SAME,
            fov: Affine::SAME,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scaling {
    pub(crate) from: u32,
    pub(crate) to: u32,
    pub(crate) ratio: f32,
    pub(crate) bones: bool,
    pub(crate) morphs: bool,
    pub(crate) switches: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MmdDialog {
    Numeric(Numeric),
    Correction(Correction),
    MorphScale(Affine),
    CenterBias([f32; 3]),
    Blink { from: u32, to: u32 },
    Scaling(Scaling),
    LipShift(i32),
    OutsideParents,
    GroundShadow(f32),
}

impl Animator {
    pub(crate) fn accept_mmd_dialog(&mut self) {
        let Some(dialog) = self.mmd.dialog.take() else {
            return;
        };
        match dialog {
            MmdDialog::Numeric(numeric) => self.enter_numbers(numeric),
            MmdDialog::Correction(correction) => self.correct(correction),
            MmdDialog::MorphScale(pair) => self.scale_morphs(pair),
            MmdDialog::CenterBias(bias) => self.bias_center(bias),
            MmdDialog::Blink { from, to } => self.register_blinks(from, to),
            MmdDialog::Scaling(scaling) => self.scale_frames(scaling),
            MmdDialog::LipShift(by) => self.shift_lips(by),
            MmdDialog::OutsideParents => {}
            MmdDialog::GroundShadow(brightness) => self.set_ground_shadow(brightness),
        }
    }
}
