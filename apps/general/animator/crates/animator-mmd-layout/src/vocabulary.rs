use std::ops::RangeInclusive;

use animator_body::Panel;
use animator_cast::{BoneTool, MmdPlace};
use rikka_types::Color;

pub const FOV_DEGREES: RangeInclusive<f32> = 1.0..=125.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Tool(BoneTool),
    AllBones,
    UnregisteredBones,
    Register,
    PlayPause,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stand {
    Model,
    Camera,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Curve,
    Model,
    Bone,
    Facial,
    Camera,
    Light,
    Shadow,
    Accessory,
    View,
    Play,
}

impl Section {
    pub const MODEL_STAND: [Section; 6] = [
        Self::Curve,
        Self::Model,
        Self::Bone,
        Self::Facial,
        Self::View,
        Self::Play,
    ];
    pub const CAMERA_STAND: [Section; 8] = [
        Self::Curve,
        Self::Model,
        Self::Camera,
        Self::Light,
        Self::Shadow,
        Self::Accessory,
        Self::View,
        Self::Play,
    ];

    pub fn of(stand: Stand) -> &'static [Section] {
        match stand {
            Stand::Model => &Self::MODEL_STAND,
            Stand::Camera => &Self::CAMERA_STAND,
        }
    }

    pub fn folds(self) -> bool {
        !matches!(self, Self::Curve | Self::Model | Self::View | Self::Play)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyRange {
    All,
    Morphs,
    Bones,
    ChosenBones,
    ChosenMorphs,
}

impl KeyRange {
    pub const ALL: [KeyRange; 5] = [
        Self::All,
        Self::Morphs,
        Self::Bones,
        Self::ChosenBones,
        Self::ChosenMorphs,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Viewpoint {
    Front,
    Back,
    Top,
    Left,
    Right,
    Bottom,
}

impl Viewpoint {
    pub const GRID: [[Viewpoint; 3]; 2] = [
        [Self::Front, Self::Back, Self::Top],
        [Self::Left, Self::Right, Self::Bottom],
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tracking {
    Model,
    Bone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShadowMode {
    Off,
    Near,
    Far,
}

impl ShadowMode {
    pub const ALL: [ShadowMode; 3] = [Self::Off, Self::Near, Self::Far];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelfShadow {
    pub mode: ShadowMode,
    pub range: f32,
}

impl SelfShadow {
    pub const RANGE: std::ops::RangeInclusive<f32> = 0.0..=10_000.0;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub color: [u8; 3],
    pub direction: [f32; 3],
}

impl Lamp {
    pub const MMD: Lamp = Lamp {
        color: [154, 154, 154],
        direction: [-0.5, -1.0, 0.5],
    };

    pub fn tint(&self) -> Color {
        let [red, green, blue] = self.color.map(|value| f32::from(value) / 255.0);
        Color::rgb(red, green, blue)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Placing {
    X,
    Y,
    Z,
    Rx,
    Ry,
    Rz,
    Scale,
}

impl Placing {
    pub const ROWS: [&'static [Placing]; 3] = [
        &[Self::X, Self::Y, Self::Z],
        &[Self::Rx, Self::Ry, Self::Rz],
        &[Self::Scale],
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::Rx => "Rx",
            Self::Ry => "Ry",
            Self::Rz => "Rz",
            Self::Scale => "Si",
        }
    }

    pub fn decimals(self) -> u8 {
        match self {
            Self::Rx | Self::Ry | Self::Rz => 1,
            Self::X | Self::Y | Self::Z | Self::Scale => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub place: MmdPlace,
    pub scale: f32,
}

impl Placement {
    pub fn get(&self, placing: Placing) -> f32 {
        match placing {
            Placing::X => self.place.position.x,
            Placing::Y => self.place.position.y,
            Placing::Z => self.place.position.z,
            Placing::Rx => self.place.angles.x,
            Placing::Ry => self.place.angles.y,
            Placing::Rz => self.place.angles.z,
            Placing::Scale => self.scale,
        }
    }
}

pub const PANELS: [Panel; 4] = [Panel::Eye, Panel::Mouth, Panel::Eyebrow, Panel::Other];
