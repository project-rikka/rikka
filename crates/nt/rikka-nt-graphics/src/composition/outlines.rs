use rikka_nt_motion::Outline;
use rikka_types::{Point, Rect};
use rikka_vector::{FillRule, Path};

use super::animation::Moment;
use super::resources::{Resource, kind};

pub(super) fn outline_of(geometry: &Resource, moment: &Moment) -> Option<Outline> {
    const START: u32 = 2;
    const END: u32 = 3;
    const OFFSET: u32 = 4;
    let mut outline = whole(geometry, moment)?;
    let start = geometry.number(START, 0.0, moment);
    let end = geometry.number(END, 1.0, moment);
    let offset = geometry.number(OFFSET, 0.0, moment);
    if start > 0.0 || end < 1.0 {
        outline.trim(start + offset, end + offset);
    }
    Some(outline)
}

fn whole(geometry: &Resource, moment: &Moment) -> Option<Outline> {
    let pair = |property: u32| {
        let [x, y] = geometry.parts(property, [0.0; 2], moment);
        Point::new(x, y)
    };
    let mut path = Path::new();
    match geometry.kind {
        kind::PATH => return geometry.outline.as_deref().cloned(),
        kind::ELLIPSE => path.add_ellipse(pair(5), pair(6)),
        kind::LINE => {
            path.move_to(pair(5));
            path.line_to(pair(6));
        }
        kind::RECTANGLE => {
            let ([left, top, right, bottom], radii) = rectangle(geometry, [0.0; 2], moment);
            let area = Rect::new(left, top, right - left, bottom - top);
            let [across, down] = radii[0];
            if across > 0.0 && down > 0.0 {
                path.add_rounded_rect(area, Point::new(across, down));
            } else {
                path.add_rect(area);
            }
        }
        kind => {
            tracing::debug!(?kind, "geometry is not known");
            return None;
        }
    }
    Some(Outline {
        path,
        rule: FillRule::NonZero,
    })
}

pub(super) fn rectangle(
    rectangle: &Resource,
    size: [f32; 2],
    moment: &Moment,
) -> ([f32; 4], [[f32; 2]; 4]) {
    const EDGES: u32 = 17;
    const RADII: u32 = 9;
    const OFFSET: u32 = 18;
    const SIZE: u32 = 19;
    const RADIUS: u32 = 20;
    const IS_INSET: u32 = 21;
    const IS_SIZED: u32 = 22;
    let is_on = |property: u32| rectangle.integer(property).is_some_and(|value| value != 0);
    if is_on(IS_SIZED) {
        let [left, top] = rectangle.parts(OFFSET, [0.0; 2], moment);
        let [width, height] = rectangle.parts(SIZE, [0.0; 2], moment);
        let radius = rectangle.parts(RADIUS, [0.0; 2], moment);
        return ([left, top, left + width, top + height], [radius; 4]);
    }
    let radii = [0, 2, 4, 6].map(|corner| {
        [RADII + corner, RADII + corner + 1].map(|property| rectangle.number(property, 0.0, moment))
    });
    if is_on(IS_INSET) {
        let [left, top, right, bottom] = rectangle.parts(EDGES, [0.0; 4], moment);
        return ([left, top, size[0] - right, size[1] - bottom], radii);
    }
    let edges = rectangle.parts(EDGES, rikka_nt_motion::area::EVERYWHERE, moment);
    (edges, radii)
}
