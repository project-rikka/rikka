use glam::{Quat, Vec2, Vec3};
use rikka_mesh_edit::EdgeId;
use rikka_spatial::{Ray, View};

use crate::lay::Lay;
use crate::operation::Operation;
use crate::session::Ground;
use crate::transform::{Reach, Transform};

/// Lengths are typed and shown in centimetres.
const CENTIMETRE: f32 = 0.01;
const LENGTH_STEP: f32 = 0.01;
const FINE_LENGTH_STEP: f32 = 0.001;
const ANGLE_STEP: f32 = 5.0;
const FINE_ANGLE_STEP: f32 = 1.0;
const SCALE_STEP: f32 = 0.1;
const FINE_SCALE_STEP: f32 = 0.01;
const FINE: f32 = 0.1;
const SMALLEST_REACH: f32 = 0.002;
const REACH_STEP: f32 = 1.15;
const MOST_CUTS: u32 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Move,
    Turn,
    Scale,
    Extrude,
    Inset,
    Bevel,
    LoopCut(EdgeId),
}

/// What a movement keeps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Along one axis: 0 for x, 1 for y, 2 for z.
    Axis(usize),
    /// Everywhere but along this axis.
    Plane(usize),
}

/// Held keys that change how a movement answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Manner {
    /// Goes in whole steps.
    pub snaps: bool,
    /// Goes ten times slower.
    pub is_fine: bool,
}

/// The number a movement stands at, for showing it beside the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Readout {
    /// Along x, y and z, in centimetres on the model and in shares of the image on the layout.
    Shift(Vec3),
    /// In the same units.
    Length(f32),
    /// In degrees.
    Angle(f32),
    Factor(f32),
    Cuts(u32),
}

/// An operation that follows the pointer until it is taken or dropped.
#[derive(Clone, Debug)]
pub struct Modal {
    kind: Kind,
    ground: Ground,
    view: View,
    pivot: Vec3,
    normal: Vec3,
    from: Vec2,
    at: Vec2,
    /// How far the pointer has come, with fine stretches counting less.
    travelled: Vec2,
    hold: Option<Hold>,
    typed: String,
    count: u32,
    reach: Option<Reach>,
    is_mirrored: bool,
    manner: Manner,
    edge: Option<[Vec3; 2]>,
    slides: bool,
}

fn unit(axis: usize) -> Vec3 {
    [Vec3::X, Vec3::Y, Vec3::Z][axis.min(2)]
}

/// Where along a line through `origin` a ray comes closest to it.
fn along_line(ray: &Ray, origin: Vec3, axis: Vec3) -> Option<f32> {
    let facing = ray.direction().dot(axis);
    let slant = 1.0 - facing * facing;
    if slant < 1e-4 {
        return None;
    }
    let offset = ray.origin() - origin;
    Some((offset.dot(axis) - offset.dot(ray.direction()) * facing) / slant)
}

fn on_plane(ray: &Ray, origin: Vec3, normal: Vec3) -> Option<Vec3> {
    let facing = ray.direction().dot(normal);
    if facing.abs() < 1e-4 {
        return None;
    }
    Some(ray.at((origin - ray.origin()).dot(normal) / facing))
}

fn snapped(value: f32, step: f32) -> f32 {
    (value / step).round() * step
}

impl Modal {
    /// Starts with the pointer at `from`, around the middle of what is picked and the direction
    /// it faces.
    #[must_use]
    pub fn new(kind: Kind, view: View, (pivot, normal): (Vec3, Vec3), from: Vec2) -> Modal {
        Modal {
            kind,
            ground: Ground::Model,
            view,
            pivot,
            normal,
            from,
            at: from,
            travelled: Vec2::ZERO,
            hold: None,
            typed: String::new(),
            count: 1,
            reach: None,
            is_mirrored: false,
            manner: Manner::default(),
            edge: None,
            slides: false,
        }
    }

    /// Moves the UV map instead of the model. Only moving, turning and scaling work there.
    #[must_use]
    pub fn on(mut self, ground: Ground) -> Modal {
        self.ground = ground;
        self
    }

    #[must_use]
    pub fn with_reach(mut self, reach: Option<Reach>) -> Modal {
        self.reach = reach;
        self
    }

    #[must_use]
    pub fn with_mirror(mut self, is_mirrored: bool) -> Modal {
        self.is_mirrored = is_mirrored;
        self
    }

    #[must_use]
    pub fn with_hold(mut self, hold: Hold) -> Modal {
        self.hold = Some(hold);
        self
    }

    /// The ends of the edge a loop cut slides along.
    #[must_use]
    pub fn with_edge(mut self, ends: [Vec3; 2]) -> Modal {
        self.edge = Some(ends);
        self
    }

    /// Lets a loop cut slide with the pointer from now on. Answers whether that is new.
    pub fn let_slide(&mut self) -> bool {
        let is_new = self.edge.is_some() && !self.slides;
        self.slides |= is_new;
        is_new
    }

    #[must_use]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    #[must_use]
    pub fn ground(&self) -> Ground {
        self.ground
    }

    /// The length that is typed and shown as one.
    fn unit(&self) -> f32 {
        match self.ground {
            Ground::Model => CENTIMETRE,
            Ground::Layout => 1.0,
        }
    }

    #[must_use]
    pub fn pivot(&self) -> Vec3 {
        self.pivot
    }

    #[must_use]
    pub fn hold(&self) -> Option<Hold> {
        self.hold
    }

    #[must_use]
    pub fn reach(&self) -> Option<Reach> {
        self.reach
    }

    #[must_use]
    pub fn typed(&self) -> &str {
        &self.typed
    }

    pub fn move_to(&mut self, at: Vec2, manner: Manner) {
        let step = at - self.at;
        self.travelled += match manner.is_fine {
            true => step * FINE,
            false => step,
        };
        self.at = at;
        self.manner = manner;
    }

    /// Keeps to an axis or plane; the same one again lets go.
    pub fn keep_to(&mut self, hold: Hold) {
        self.hold = (self.hold != Some(hold)).then_some(hold);
    }

    /// Takes a typed character of a number. Answers whether it belongs to one.
    pub fn type_in(&mut self, character: char) -> bool {
        match character {
            '0'..='9' => self.typed.push(character),
            '.' if !self.typed.contains('.') => self.typed.push('.'),
            '-' if self.typed.starts_with('-') => {
                self.typed.remove(0);
            }
            '-' => self.typed.insert(0, '-'),
            _ => return false,
        }
        true
    }

    /// Takes the last typed character back. Answers whether there was one.
    pub fn erase(&mut self) -> bool {
        self.typed.pop().is_some()
    }

    /// Turns the wheel: more cuts or segments, or a wider reach.
    pub fn step(&mut self, more: bool) {
        match self.kind {
            Kind::LoopCut(_) | Kind::Bevel => {
                self.count = match more {
                    true => (self.count + 1).min(MOST_CUTS),
                    false => self.count.saturating_sub(1).max(1),
                };
            }
            _ => {
                if let Some(reach) = &mut self.reach {
                    let factor = if more { REACH_STEP } else { 1.0 / REACH_STEP };
                    reach.radius = (reach.radius * factor).max(SMALLEST_REACH);
                }
            }
        }
    }

    fn number(&self) -> Option<f32> {
        match self.typed.as_str() {
            "" | "-" | "." | "-." => None,
            typed => typed.parse().ok(),
        }
    }

    fn pointer(&self) -> Vec2 {
        self.from + self.travelled
    }

    fn rays(&self) -> Option<(Ray, Ray)> {
        let from = self.view.pick_ray(self.from)?;
        Some((from, self.view.pick_ray(self.pointer())?))
    }

    fn ahead(&self) -> Vec3 {
        let seen = self.view.project(self.pivot);
        seen.and_then(|seen| self.view.pick_ray(seen.position))
            .map_or(Vec3::NEG_Z, |ray| ray.direction())
    }

    /// The size of a pixel where the pivot is, in metres.
    fn pixel(&self) -> f32 {
        let size = || {
            let seen = self.view.project(self.pivot)?;
            let here = self.view.pick_ray(seen.position)?;
            let beside = self.view.pick_ray(seen.position + Vec2::X)?;
            let ahead = here.direction();
            let beside = on_plane(&beside, self.pivot, ahead)?;
            Some(on_plane(&here, self.pivot, ahead)?.distance(beside))
        };
        size().unwrap_or(1e-3)
    }

    fn length(&self, pointed: f32) -> f32 {
        if let Some(number) = self.number() {
            return number * self.unit();
        }
        match (self.manner.snaps, self.manner.is_fine) {
            (true, true) => snapped(pointed, FINE_LENGTH_STEP),
            (true, false) => snapped(pointed, LENGTH_STEP),
            (false, _) => pointed,
        }
    }

    fn shift_along(&self, axis: Vec3) -> f32 {
        let pointed = self.rays().and_then(|(from, to)| {
            Some(along_line(&to, self.pivot, axis)? - along_line(&from, self.pivot, axis)?)
        });
        self.length(pointed.unwrap_or(0.0))
    }

    fn shift(&self) -> Vec3 {
        if let Some(Hold::Axis(axis)) = self.hold {
            return unit(axis) * self.shift_along(unit(axis));
        }
        if let Some(number) = self.number() {
            let first = match self.hold {
                Some(Hold::Plane(0)) => Vec3::Y,
                _ => Vec3::X,
            };
            return first * number * self.unit();
        }
        let normal = match self.hold {
            Some(Hold::Plane(axis)) => unit(axis),
            _ => self.ahead(),
        };
        let pointed = self.rays().and_then(|(from, to)| {
            let start = on_plane(&from, self.pivot, normal)?;
            Some(on_plane(&to, self.pivot, normal)? - start)
        });
        let pointed = pointed.unwrap_or(Vec3::ZERO);
        Vec3::from_array(pointed.to_array().map(|part| self.length(part)))
    }

    fn arms(&self) -> Option<(Vec2, Vec2)> {
        let middle = self.view.project(self.pivot)?.position;
        Some((self.from - middle, self.pointer() - middle))
    }

    /// In degrees, counter-clockwise as seen.
    fn angle(&self) -> f32 {
        if let Some(number) = self.number() {
            return number;
        }
        let pointed = self.arms().map_or(0.0, |(from, to)| {
            -from.perp_dot(to).atan2(from.dot(to)).to_degrees()
        });
        match (self.manner.snaps, self.manner.is_fine) {
            (true, true) => snapped(pointed, FINE_ANGLE_STEP),
            (true, false) => snapped(pointed, ANGLE_STEP),
            (false, _) => pointed,
        }
    }

    fn turn(&self) -> Quat {
        let towards = -self.ahead();
        let axis = match self.hold {
            Some(Hold::Axis(axis) | Hold::Plane(axis)) => {
                let axis = unit(axis);
                match self.number().is_none() && axis.dot(towards) < 0.0 {
                    true => -axis,
                    false => axis,
                }
            }
            None => towards,
        };
        Quat::from_axis_angle(axis, self.angle().to_radians())
    }

    fn factor(&self) -> f32 {
        if let Some(number) = self.number() {
            return number;
        }
        let pointed = self
            .arms()
            .map_or(1.0, |(from, to)| to.length() / from.length().max(1.0));
        match (self.manner.snaps, self.manner.is_fine) {
            (true, true) => snapped(pointed, FINE_SCALE_STEP),
            (true, false) => snapped(pointed, SCALE_STEP),
            (false, _) => pointed,
        }
    }

    fn scale(&self) -> Vec3 {
        let factor = self.factor();
        let mut scale = Vec3::splat(factor);
        match self.hold {
            Some(Hold::Axis(axis)) => {
                scale = Vec3::ONE;
                scale[axis.min(2)] = factor;
            }
            Some(Hold::Plane(axis)) => scale[axis.min(2)] = 1.0,
            None => {}
        }
        scale
    }

    /// How far the pointer went inwards, towards the pivot.
    fn inwards(&self) -> f32 {
        let pointed = self
            .arms()
            .map_or(0.0, |(from, to)| from.length() - to.length());
        self.length(pointed * self.pixel()).max(0.0)
    }

    /// From -1 to 1, towards the ends of the cut edge.
    fn slide(&self) -> f32 {
        if let Some(number) = self.number() {
            return number.clamp(-1.0, 1.0);
        }
        let seen = self.edge.filter(|_| self.slides);
        let seen = seen.and_then(|[a, b]| self.view.project_segment(a, b));
        seen.map_or(0.0, |seen| {
            let along = seen.end - seen.start;
            let share = (self.at - seen.start).dot(along) / along.length_squared().max(1e-6);
            (share * 2.0 - 1.0).clamp(-1.0, 1.0)
        })
    }

    /// The operation as the pointer or the typed number has it.
    #[must_use]
    pub fn operation(&self) -> Operation {
        let transform = Transform {
            reach: self.reach,
            mirror: self.is_mirrored && self.ground == Ground::Model,
            ..Transform::around(self.pivot)
        };
        let transformed = |transform: Transform| match self.ground {
            Ground::Model => Operation::Transform(transform),
            Ground::Layout => Operation::Lay(Lay::Transform(transform)),
        };
        match self.kind {
            Kind::Move => transformed(Transform {
                shift: self.shift(),
                ..transform
            }),
            Kind::Turn => transformed(Transform {
                turn: self.turn(),
                ..transform
            }),
            Kind::Scale => transformed(Transform {
                scale: self.scale(),
                ..transform
            }),
            Kind::Extrude if self.hold.is_some() => Operation::Extrude {
                height: 0.0,
                shift: self.shift(),
                individual: false,
            },
            Kind::Extrude => Operation::Extrude {
                height: 0.0,
                shift: self.normal * self.shift_along(self.normal),
                individual: false,
            },
            Kind::Inset => Operation::Inset {
                width: self.inwards(),
                depth: 0.0,
                individual: false,
            },
            Kind::Bevel => Operation::Bevel {
                width: self.length(self.travelled.length() * self.pixel()).max(0.0),
                segments: self.count,
                profile: 0.5,
                points: false,
            },
            Kind::LoopCut(edge) => Operation::LoopCut {
                edge,
                cuts: self.count,
                slide: self.slide(),
            },
        }
    }

    #[must_use]
    pub fn readout(&self) -> Readout {
        let length = |metres: f32| Readout::Length(metres / self.unit());
        match (self.kind, self.hold) {
            (Kind::Move | Kind::Extrude, Some(Hold::Axis(axis))) => {
                length(self.shift_along(unit(axis)))
            }
            (Kind::Move, _) | (Kind::Extrude, Some(_)) => {
                Readout::Shift(self.shift() / self.unit())
            }
            (Kind::Extrude, None) => length(self.shift_along(self.normal)),
            (Kind::Turn, _) => Readout::Angle(self.angle()),
            (Kind::Scale, _) => Readout::Factor(self.factor()),
            (Kind::Inset, _) => length(self.inwards()),
            (Kind::Bevel, _) => {
                length(self.length(self.travelled.length() * self.pixel()).max(0.0))
            }
            (Kind::LoopCut(_), _) => Readout::Cuts(self.count),
        }
    }
}
