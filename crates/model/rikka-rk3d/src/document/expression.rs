use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::Names;
use crate::key::Key;
use crate::reference::ElementRef;

/// A named control that moves morphs, materials, bones and other expressions together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expression {
    pub key: Key,
    pub name: String,
    #[serde(default, skip_serializing_if = "Names::is_empty")]
    pub names: Names,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<Role>,
    /// Only ever fully on or off.
    pub binary: bool,
    pub blink: Suppression,
    pub look_at: Suppression,
    pub mouth: Suppression,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub morphs: Vec<MorphBind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub materials: Vec<MaterialBind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub textures: Vec<TextureBind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bones: Vec<BoneBind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expressions: Vec<ExpressionBind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmd: Option<MmdExpression>,
}

impl Expression {
    #[must_use]
    pub fn new(key: Key, name: impl Into<String>) -> Expression {
        Expression {
            key,
            name: name.into(),
            names: Names::new(),
            roles: Vec::new(),
            binary: false,
            blink: Suppression::None,
            look_at: Suppression::None,
            mouth: Suppression::None,
            morphs: Vec::new(),
            materials: Vec::new(),
            textures: Vec::new(),
            bones: Vec::new(),
            expressions: Vec::new(),
            mmd: None,
        }
    }
}

/// What an expression does to blinking, gaze or speech while it shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Suppression {
    #[default]
    None,
    Block,
    Blend,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Viseme {
    Sil,
    Pp,
    Ff,
    Th,
    Dd,
    Kk,
    Ch,
    Ss,
    Nn,
    Rr,
    Aa,
    E,
    Ih,
    Oh,
    Ou,
}

impl Viseme {
    pub const ALL: [Viseme; 15] = [
        Self::Sil,
        Self::Pp,
        Self::Ff,
        Self::Th,
        Self::Dd,
        Self::Kk,
        Self::Ch,
        Self::Ss,
        Self::Nn,
        Self::Rr,
        Self::Aa,
        Self::E,
        Self::Ih,
        Self::Oh,
        Self::Ou,
    ];
}

/// The panel of MMD that lists an expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MmdPanel {
    Eyebrow,
    Eye,
    Mouth,
    Other,
    Hidden,
}

/// What other programs know an expression as.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Role {
    /// A preset of VRM 1.0, such as `happy` or `blinkLeft`.
    Vrm {
        preset: String,
    },
    Viseme {
        sound: Viseme,
    },
    Mmd {
        panel: MmdPanel,
    },
    /// A shape of Unified Expressions, such as `JawOpen`.
    Unified {
        shape: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MorphBind {
    pub morph: ElementRef,
    pub weight: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MaterialOperation {
    /// Moves towards the value, a linear colour, as VRM does.
    Target,
    /// Multiplies the display-encoded colour, as MMD does.
    Multiply,
    /// Adds to the display-encoded colour, as MMD does.
    Add,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MaterialProperty {
    BaseColor,
    EmissiveColor,
    ShadeColor,
    MatcapColor,
    RimColor,
    OutlineColor,
    OutlineWidth,
    SpecularColor,
    SpecularPower,
    AmbientColor,
    TextureTint,
    SphereTint,
    ToonTint,
}

impl MaterialProperty {
    /// How many numbers a value of this property has.
    #[must_use]
    pub fn width(self) -> usize {
        match self {
            Self::OutlineWidth | Self::SpecularPower => 1,
            Self::SpecularColor | Self::AmbientColor => 3,
            _ => 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialBind {
    /// Every material when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<ElementRef>,
    pub property: MaterialProperty,
    pub operation: MaterialOperation,
    pub value: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextureBind {
    pub material: ElementRef,
    pub offset: Vec2,
    pub scale: Vec2,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoneBind {
    pub bone: ElementRef,
    pub translation: Vec3,
    pub rotation: Quat,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpressionBind {
    pub expression: Key,
    pub weight: f32,
}

/// Morph kinds only PMX 2.1 has.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdExpression {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flips: Vec<ExpressionBind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub impulses: Vec<Impulse>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Impulse {
    pub body: ElementRef,
    pub local: bool,
    pub velocity: Vec3,
    pub torque: Vec3,
}
