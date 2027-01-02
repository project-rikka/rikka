use super::animation::Moment;
use super::resources::{Node, Resource, kind};
use rikka_nt_motion::Space;

pub(super) fn space_of(transform: Option<&Node>, size: [f32; 2], moment: &Moment) -> Space {
    const LIST: u32 = 1;
    let Some(transform) = transform.map(|transform| transform.read()) else {
        return Space::NONE;
    };
    let transform = &*transform;
    let pair = |first: u32, usual: f32| {
        [first, first + 1].map(|property| transform.number(property, usual, moment))
    };
    let three = |first: u32, usual: f32| {
        [first, first + 1, first + 2].map(|property| transform.number(property, usual, moment))
    };
    let flat = |[x, y]: [f32; 2]| [x, y, 0.0];
    match transform.kind {
        kind::TRANSLATION => Space::offset(flat(pair(1, 0.0))),
        kind::TRANSLATION_3D => Space::offset(three(1, 0.0)),
        kind::SCALE => {
            let [x, y] = pair(1, 1.0);
            Space::scaled([x, y, 1.0], flat(pair(3, 0.0)))
        }
        kind::SCALE_3D => Space::scaled(three(1, 1.0), three(4, 0.0)),
        kind::ROTATION => Space::turned_flat(transform.number(1, 0.0, moment), pair(2, 0.0)),
        kind::ROTATION_3D => {
            let axis = [
                transform.number(2, 0.0, moment),
                transform.number(3, 0.0, moment),
                transform.number(4, 1.0, moment),
            ];
            let angle = transform.number(1, 0.0, moment).to_radians();
            Space::turned(angle, axis, three(5, 0.0))
        }
        kind::SKEW => Space::skewed(pair(1, 0.0), pair(3, 0.0)),
        kind::MATRIX => Space::flat(transform.usual_parts(7, moment)),
        kind::MATRIX_3D => Space(transform.usual_parts(17, moment)),
        kind::TRANSFORMS | kind::TRANSFORMS_3D => transform
            .references(LIST)
            .iter()
            .fold(Space::NONE, |space, next| {
                space.then(&space_of(Some(next), size, moment))
            }),
        kind::COMPONENTS_3D => components(transform, size, moment),
        kind::COMPONENTS => Space::flat(flat_components(transform, size, moment)),
        kind => {
            tracing::debug!(?kind, "transform is not applied");
            Space::NONE
        }
    }
}

fn components(parts: &Resource, size: [f32; 2], moment: &Moment) -> Space {
    const ANCHOR: u32 = 1;
    const CENTER: u32 = 2;
    const OFFSET: u32 = 3;
    const ORIENTATION: u32 = 4;
    const ANGLE: u32 = 5;
    const AXIS: u32 = 7;
    const SCALE: u32 = 8;
    const MATRIX: u32 = 9;
    let anchor: [f32; 2] = parts.usual_parts(ANCHOR, moment);
    let center: [f32; 3] = parts.usual_parts(CENTER, moment);
    let offset: [f32; 3] = parts.usual_parts(OFFSET, moment);
    let [anchor_x, anchor_y] = [0, 1].map(|axis| anchor[axis] * size[axis]);
    let [center_x, center_y, center_z] = center;
    let back = [-center_x - anchor_x, -center_y - anchor_y, -center_z];
    let forth = [0, 1, 2].map(|axis| center[axis] + offset[axis]);
    Space(parts.usual_parts(MATRIX, moment))
        .then(&Space::offset(back))
        .then(&Space::scaled(parts.usual_parts(SCALE, moment), [0.0; 3]))
        .then(&Space::turned(
            parts.number(ANGLE, 0.0, moment),
            parts.usual_parts(AXIS, moment),
            [0.0; 3],
        ))
        .then(&Space::oriented(parts.usual_parts(ORIENTATION, moment)))
        .then(&Space::offset(forth))
}

pub(super) fn flat_components(parts: &Resource, size: [f32; 2], moment: &Moment) -> [f32; 6] {
    const ANCHOR: u32 = 1;
    const CENTER: u32 = 2;
    const OFFSET: u32 = 3;
    const ANGLE: u32 = 4;
    const SCALE: u32 = 6;
    const MATRIX: u32 = 7;
    if parts.kind != kind::COMPONENTS {
        return Space::NONE.flattened();
    }
    let anchor: [f32; 2] = parts.usual_parts(ANCHOR, moment);
    let center: [f32; 2] = parts.usual_parts(CENTER, moment);
    let offset: [f32; 2] = parts.usual_parts(OFFSET, moment);
    let scale: [f32; 2] = parts.usual_parts(SCALE, moment);
    let [center_x, center_y] = center;
    let angle = parts.number(ANGLE, 0.0, moment);
    Space::offset([-anchor[0] * size[0], -anchor[1] * size[1], 0.0])
        .then(&Space::scaled(
            [scale[0], scale[1], 1.0],
            [center_x, center_y, 0.0],
        ))
        .then(&Space::turned_flat(angle.to_degrees(), center))
        .then(&Space::offset([offset[0], offset[1], 0.0]))
        .then(&Space::flat(parts.usual_parts(MATRIX, moment)))
        .flattened()
}
