use glam::Vec3;

/// What is left of a brush at no pressure at all.
const LEAST: f32 = 0.08;
/// Surfaces that turn away from the dab by this much or more take no paint.
const AWAY: f32 = 0.0;
const TOWARDS: f32 = 0.35;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    #[default]
    Paint,
    /// Takes the layer away.
    Erase,
}

/// What the pressure of a pen changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pressure {
    pub size: bool,
    pub flow: bool,
}

/// How a stroke looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brush {
    pub mode: Mode,
    /// The values pixels get, from 0 to 1.
    pub color: Vec3,
    /// In metres.
    pub radius: f32,
    /// How much of the radius is fully covered, from 0 to 1.
    pub hardness: f32,
    /// The most a whole stroke covers.
    pub opacity: f32,
    /// How much one dab covers.
    pub flow: f32,
    pub pressure: Pressure,
    /// Paints the other side of the figure too.
    pub is_mirrored: bool,
}

impl Default for Brush {
    fn default() -> Brush {
        Brush {
            mode: Mode::Paint,
            color: Vec3::ZERO,
            radius: 0.01,
            hardness: 0.6,
            opacity: 1.0,
            flow: 1.0,
            pressure: Pressure {
                size: true,
                flow: false,
            },
            is_mirrored: false,
        }
    }
}

impl Brush {
    /// The radius at a pressure from 0 to 1.
    #[must_use]
    pub fn radius_at(&self, pressure: f32) -> f32 {
        match self.pressure.size {
            true => self.radius * (LEAST + (1.0 - LEAST) * pressure.clamp(0.0, 1.0)),
            false => self.radius,
        }
    }

    pub(crate) fn flow_at(&self, pressure: f32) -> f32 {
        match self.pressure.flow {
            true => self.flow * pressure.clamp(0.0, 1.0),
            false => self.flow,
        }
    }

    /// How much a dab covers at a share of its radius from the middle.
    pub(crate) fn cover(&self, share: f32) -> f32 {
        let hard = self.hardness.clamp(0.0, 0.98);
        let fade = ((1.0 - share) / (1.0 - hard)).clamp(0.0, 1.0);
        fade * fade * (3.0 - 2.0 * fade)
    }

    /// How much a surface takes that faces this far towards the dab.
    pub(crate) fn facing(towards: f32) -> f32 {
        ((towards - AWAY) / (TOWARDS - AWAY)).clamp(0.0, 1.0)
    }
}
