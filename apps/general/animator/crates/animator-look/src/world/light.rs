use animator_prop::Holder;
use rikka_renderer_3d::ShadowQuality;
use rikka_renderer_3d::glam::{EulerRot, Mat4, Quat, Vec3};
use rikka_shader_graph::NodeId;

use crate::asset::Asset;
use crate::name::Name;
use crate::world::choice::{Choice, choices};

pub const LIGHT_KIND: &str = "kind";
pub const LIGHT_ANCHOR: &str = "anchor";
pub const LIGHT_POSITION: &str = "position";
pub const LIGHT_YAW: &str = "yaw";
pub const LIGHT_PITCH: &str = "pitch";
pub const LIGHT_FOLLOWS: &str = "follows";
pub const LIGHT_HOLDER: &str = "holder";
pub const LIGHT_BONE: &str = "bone";

const LEVEL: f32 = 1e-6;
const FRONT_REACH: f32 = 1.6;
const FRONT_RISE: f32 = 0.7;
const FRONT_TURN: f32 = 35.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LightKind {
    Directional,
    #[default]
    Point,
    Spot,
    Rect,
    Disc,
    Sphere,
    Tube,
}

choices!(LightKind, [
    LightKind::Directional => "directional",
    LightKind::Point => "point",
    LightKind::Spot => "spot",
    LightKind::Rect => "rect",
    LightKind::Disc => "disc",
    LightKind::Sphere => "sphere",
    LightKind::Tube => "tube",
]);

impl LightKind {
    #[must_use]
    pub fn is_area(self) -> bool {
        matches!(self, Self::Rect | Self::Disc | Self::Sphere | Self::Tube)
    }

    #[must_use]
    pub fn is_aimed(self) -> bool {
        !matches!(self, Self::Point | Self::Sphere)
    }

    #[must_use]
    pub fn reads(self, anchor: LightAnchor, port: &str) -> bool {
        let placed = anchor == LightAnchor::Placed;
        match port {
            "azimuth" | "elevation" => !placed,
            "distance" => !placed && self != Self::Directional,
            LIGHT_POSITION => placed,
            LIGHT_YAW | LIGHT_PITCH => placed && self.is_aimed(),
            LIGHT_FOLLOWS | LIGHT_HOLDER | LIGHT_BONE => placed,
            "range" => self != Self::Directional,
            "inner" | "outer" => self == Self::Spot,
            "width" | "height" => self == Self::Rect,
            "radius" => matches!(self, Self::Disc | Self::Sphere | Self::Tube),
            "length" => self == Self::Tube,
            "profile" => matches!(self, Self::Point | Self::Spot),
            _ => true,
        }
    }

    #[must_use]
    pub fn takes(self, unit: LightUnit) -> bool {
        match unit {
            LightUnit::Relative => true,
            LightUnit::Lux => self == Self::Directional,
            LightUnit::Candela => matches!(self, Self::Point | Self::Spot),
            LightUnit::Nits => self.is_area(),
            LightUnit::Lumens => self != Self::Directional,
        }
    }

    pub fn units(self) -> impl Iterator<Item = LightUnit> {
        LightUnit::ORDER
            .iter()
            .copied()
            .filter(move |unit| self.takes(*unit))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LightUnit {
    #[default]
    Relative,
    Lux,
    Candela,
    Lumens,
    Nits,
}

choices!(LightUnit, [
    LightUnit::Relative => "relative",
    LightUnit::Lux => "lux",
    LightUnit::Candela => "candela",
    LightUnit::Lumens => "lumens",
    LightUnit::Nits => "nits",
]);

impl LightUnit {
    #[must_use]
    pub fn span(self) -> (f32, f32) {
        match self {
            Self::Relative => (0.0, 20.0),
            Self::Lux => (0.0, 120_000.0),
            Self::Candela => (0.0, 5_000.0),
            Self::Lumens => (0.0, 20_000.0),
            Self::Nits => (0.0, 50_000.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LightAnchor {
    #[default]
    Camera,
    World,
    Placed,
}

choices!(LightAnchor, [
    LightAnchor::Camera => "camera",
    LightAnchor::World => "world",
    LightAnchor::Placed => "placed",
]);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LightFollow {
    #[default]
    World,
    Figure,
    Item,
}

choices!(LightFollow, [
    LightFollow::World => "world",
    LightFollow::Figure => "figure",
    LightFollow::Item => "item",
]);

impl LightFollow {
    #[must_use]
    pub fn from_holder(holder: Option<&Holder>) -> Self {
        match holder {
            None => Self::World,
            Some(Holder::Figure(_)) => Self::Figure,
            Some(Holder::Item(_)) => Self::Item,
        }
    }
}

#[must_use]
pub fn rigid(world: Mat4) -> Mat4 {
    let (_, rotation, translation) = world.to_scale_rotation_translation();
    Mat4::from_rotation_translation(rotation.normalize(), translation)
}

fn turn_of(parent: Mat4) -> Quat {
    parent.to_scale_rotation_translation().1.normalize()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LightAim {
    pub yaw: f32,
    pub pitch: f32,
}

impl LightAim {
    #[must_use]
    pub fn toward(direction: Vec3) -> Self {
        Self::toward_near(direction, Self::default())
    }

    #[must_use]
    pub fn toward_near(direction: Vec3, near: Self) -> Self {
        let direction = direction.normalize_or(near.direction());
        let flat = Vec3::new(direction.x, 0.0, direction.z).length();
        let yaw = match flat > LEVEL {
            true => nearest_turn((-direction.x).atan2(-direction.z), near.yaw),
            false => near.yaw,
        };
        Self {
            yaw,
            pitch: direction.y.clamp(-1.0, 1.0).asin(),
        }
    }

    #[must_use]
    pub fn rotation(self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }

    #[must_use]
    pub fn direction(self) -> Vec3 {
        self.rotation() * Vec3::NEG_Z
    }

    #[must_use]
    pub fn across(self) -> Vec3 {
        self.rotation() * Vec3::NEG_X
    }
}

fn nearest_turn(angle: f32, near: f32) -> f32 {
    let turn = std::f32::consts::TAU;
    angle + ((near - angle) / turn).round() * turn
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightPlacement {
    pub position: Vec3,
    pub aim: LightAim,
}

impl LightPlacement {
    #[must_use]
    pub fn frame(&self) -> LightFrame {
        LightFrame {
            position: self.position,
            toward: self.aim.direction(),
            across: self.aim.across(),
        }
    }

    #[must_use]
    pub fn aimed(position: Vec3, target: Vec3) -> Self {
        Self {
            position,
            aim: LightAim::toward(target - position),
        }
    }

    #[must_use]
    pub fn placed_in(self, parent: Mat4) -> Self {
        Self {
            position: parent.transform_point3(self.position),
            aim: LightAim::toward_near(turn_of(parent) * self.aim.direction(), self.aim),
        }
    }

    #[must_use]
    pub fn seen_from(self, parent: Mat4) -> Self {
        Self {
            position: parent.inverse().transform_point3(self.position),
            aim: LightAim::toward_near(turn_of(parent).inverse() * self.aim.direction(), self.aim),
        }
    }

    #[must_use]
    pub fn in_front(eye: Vec3, focus: Vec3) -> Self {
        let towards = eye - focus;
        let front = Vec3::new(towards.x, 0.0, towards.z).normalize_or(Vec3::Z);
        let side = Quat::from_rotation_y(FRONT_TURN.to_radians()) * front;
        Self::aimed(focus + side * FRONT_REACH + Vec3::Y * FRONT_RISE, focus)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightFrame {
    pub position: Vec3,
    pub toward: Vec3,
    pub across: Vec3,
}

impl LightFrame {
    #[must_use]
    pub fn placed_in(self, parent: Mat4) -> Self {
        let turn = turn_of(parent);
        Self {
            position: parent.transform_point3(self.position),
            toward: turn * self.toward,
            across: turn * self.across,
        }
    }

    #[must_use]
    pub fn placement(&self) -> LightPlacement {
        LightPlacement {
            position: self.position,
            aim: LightAim::toward(self.toward),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightLook {
    pub node: Vec<NodeId>,
    pub enabled: bool,
    pub kind: LightKind,
    pub color: Vec3,
    pub intensity: f32,
    pub unit: LightUnit,
    pub anchor: LightAnchor,
    pub azimuth: f32,
    pub elevation: f32,
    pub distance: f32,
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub range: f32,
    pub inner: f32,
    pub outer: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub length: f32,
    pub shadow: ShadowQuality,
    pub two_sided: bool,
    pub source_size: f32,
    pub profile: Option<Asset>,
    pub figures: Vec<Name>,
    pub holder: Option<Holder>,
}

impl Default for LightLook {
    fn default() -> Self {
        Self {
            node: Vec::new(),
            enabled: true,
            kind: LightKind::Point,
            color: Vec3::new(1.0, 0.72, 0.5),
            intensity: 4.0,
            unit: LightUnit::Relative,
            anchor: LightAnchor::Camera,
            azimuth: 150f32.to_radians(),
            elevation: 30f32.to_radians(),
            distance: 2.5,
            position: Vec3::new(0.0, 2.2, 1.8),
            yaw: 0.0,
            pitch: -0.5,
            range: 6.5,
            inner: 20f32.to_radians(),
            outer: 30f32.to_radians(),
            width: 1.0,
            height: 1.0,
            radius: 0.25,
            length: 1.0,
            shadow: ShadowQuality::None,
            two_sided: false,
            source_size: 0.0,
            profile: None,
            figures: Vec::new(),
            holder: None,
        }
    }
}

impl LightLook {
    #[must_use]
    pub fn lights(&self, figure: &str) -> bool {
        self.figures.is_empty() || self.figures.iter().any(|name| name.as_str() == figure)
    }

    #[must_use]
    pub fn shines(&self) -> bool {
        self.enabled && self.intensity > 0.0
    }

    #[must_use]
    pub fn measured(&self) -> LightUnit {
        match self.kind.takes(self.unit) {
            true => self.unit,
            false => LightUnit::Relative,
        }
    }

    #[must_use]
    pub fn aim(&self) -> LightAim {
        LightAim {
            yaw: self.yaw,
            pitch: self.pitch,
        }
    }

    pub fn place(&mut self, placement: LightPlacement) {
        self.anchor = LightAnchor::Placed;
        self.position = placement.position;
        self.yaw = placement.aim.yaw;
        self.pitch = placement.aim.pitch;
    }

    #[must_use]
    pub fn placement(&self, focus: Vec3, eye: Vec3) -> LightPlacement {
        match self.anchor {
            LightAnchor::Placed => LightPlacement {
                position: self.position,
                aim: self.aim(),
            },
            LightAnchor::Camera | LightAnchor::World => self.frame(focus, eye).placement(),
        }
    }

    #[must_use]
    pub fn parent(&self, world_of: impl FnOnce(&Holder) -> Option<Mat4>) -> Option<Mat4> {
        if self.anchor != LightAnchor::Placed {
            return None;
        }
        world_of(self.holder.as_ref()?).map(rigid)
    }

    #[must_use]
    pub fn frame_in(&self, parent: Option<Mat4>, focus: Vec3, eye: Vec3) -> LightFrame {
        let frame = self.frame(focus, eye);
        match parent {
            Some(parent) if self.anchor == LightAnchor::Placed => frame.placed_in(parent),
            _ => frame,
        }
    }

    #[must_use]
    pub fn profile_orientation(&self, parent: Option<Mat4>) -> Option<Quat> {
        if self.anchor != LightAnchor::Placed {
            return None;
        }
        let turn = parent.map_or(Quat::IDENTITY, turn_of);
        Some(match self.kind {
            LightKind::Spot => {
                turn * self.aim().rotation() * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
            }
            _ => turn * Quat::from_rotation_y(self.yaw),
        })
    }

    #[must_use]
    pub fn frame(&self, focus: Vec3, eye: Vec3) -> LightFrame {
        if self.anchor == LightAnchor::Placed {
            return LightPlacement {
                position: self.position,
                aim: self.aim(),
            }
            .frame();
        }
        let offset = self.offset(focus, eye);
        let toward = -offset;
        LightFrame {
            position: focus + offset * self.distance,
            toward,
            across: Vec3::Y.cross(toward).normalize_or(Vec3::X),
        }
    }

    fn offset(&self, focus: Vec3, eye: Vec3) -> Vec3 {
        let front = match self.anchor {
            LightAnchor::Camera => {
                let towards = eye - focus;
                Vec3::new(towards.x, 0.0, towards.z).normalize_or(Vec3::Z)
            }
            LightAnchor::World | LightAnchor::Placed => Vec3::Z,
        };
        let (sin, cos) = self.azimuth.sin_cos();
        let across = Vec3::new(
            front.x * cos + front.z * sin,
            0.0,
            front.z * cos - front.x * sin,
        );
        let (rise, flat) = self.elevation.sin_cos();
        across * flat + Vec3::Y * rise
    }
}
