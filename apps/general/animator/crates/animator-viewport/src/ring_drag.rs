use animator_stage::Lens;
use rikka_app::prelude::*;
use rikka_model::glam::Vec3;

use crate::easy::on_plane;

const EDGE_ON: f32 = 0.25;
const TANGENT_PROBE: f32 = 0.05;
const FLAT_PACE: f32 = 100.0;
const SHORT: f32 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Plane {
        last: Vec3,
    },
    Tangent {
        press: Point,
        along: Point,
        pace: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RingDrag {
    centre: Vec3,
    axis: Vec3,
    way: Way,
    turned: f32,
}

impl RingDrag {
    pub(crate) fn new(lens: &Lens, centre: Vec3, axis: Vec3, grip: Vec3, press: Point) -> Self {
        let axis = axis.normalize_or(Vec3::Y);
        let facing = axis.dot(lens.ahead(centre)).abs() >= EDGE_ON;
        let way = match facing
            .then(|| on_plane(centre, axis, lens.ray(press)))
            .flatten()
        {
            Some(last) => Way::Plane { last },
            None => tangent(lens, centre, axis, grip, press),
        };
        Self {
            centre,
            axis,
            way,
            turned: 0.0,
        }
    }

    pub(crate) fn advance(&mut self, lens: &Lens, at: Point) -> f32 {
        match &mut self.way {
            Way::Plane { last } => {
                if let Some(hit) = on_plane(self.centre, self.axis, lens.ray(at)) {
                    let from = (*last - self.centre).reject_from_normalized(self.axis);
                    let to = (hit - self.centre).reject_from_normalized(self.axis);
                    if from.length() > SHORT && to.length() > SHORT {
                        self.turned += from.cross(to).dot(self.axis).atan2(from.dot(to));
                    }
                    *last = hit;
                }
            }
            Way::Tangent { press, along, pace } => {
                let moved = at - *press;
                self.turned = (moved.x * along.x + moved.y * along.y) / *pace;
            }
        }
        self.turned
    }
}

fn tangent(lens: &Lens, centre: Vec3, axis: Vec3, grip: Vec3, press: Point) -> Way {
    let ahead = axis.cross(grip - centre);
    let flat = Way::Tangent {
        press,
        along: Point::new(1.0, 0.0),
        pace: FLAT_PACE,
    };
    let (Some(from), Some(to)) = (
        lens.project(grip),
        lens.project(grip + ahead * TANGENT_PROBE),
    ) else {
        return flat;
    };
    let length = from.distance(to);
    if length <= SHORT {
        return flat;
    }
    Way::Tangent {
        press,
        along: (to - from) * (1.0 / length),
        pace: length / TANGENT_PROBE,
    }
}
