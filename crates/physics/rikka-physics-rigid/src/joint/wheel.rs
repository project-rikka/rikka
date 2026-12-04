use super::axes::Axes;
use super::builder::Joint;
use super::drive::Drive;
use super::motion::{Axis, Motion};
use super::spring::Spring;
use crate::BodyId;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    axes: Axes,
}

impl Wheel {
    pub fn axes(&self) -> &Axes {
        &self.axes
    }

    pub fn new(body_a: BodyId, body_b: BodyId) -> Joint<Wheel> {
        let mut axes = Axes::uniform(Motion::Locked);
        axes.set_motion(Axis::LinearY, Motion::Free);
        axes.set_motion(Axis::Twist, Motion::Free);
        axes.set_drive(
            Axis::LinearY,
            Drive::spring(Spring::hertz(1.0).damping_ratio(0.7)),
        );
        Joint::new(body_a, body_b, Wheel { axes })
    }
}

impl Joint<Wheel> {
    pub fn suspension(mut self, spring: Spring) -> Self {
        self.params.axes.set_spring(Axis::LinearY, spring);
        self
    }
}

impl rikka_file_format::Codec for Wheel {
    type Error = crate::Error;

    fn encode(&self, out: &mut rikka_file_format::Writer<'_>) {
        self.axes.encode(out);
    }

    fn decode(input: &mut rikka_file_format::Reader<'_>) -> crate::Result<Self> {
        Ok(Self {
            axes: Axes::decode(input)?,
        })
    }
}
