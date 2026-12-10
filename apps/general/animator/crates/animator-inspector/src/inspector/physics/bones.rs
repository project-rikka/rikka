use animator_cast::Figure;
use animator_cloth::FigurePhysics;
use animator_ui::{framed, labelled};
use rikka_app::prelude::*;

use super::tuning::dial_slider;
use crate::{Desk, Dial};

const MARKS: usize = 5;

pub(super) fn bones(desk: Desk<'_>, figure: &Figure) -> Element {
    let body = match figure.rig.is_empty() {
        true => text(tr!("animator.physics.bones.empty"))
            .caption()
            .muted()
            .any(),
        false => gravity(desk, figure.physics),
    };
    framed(vec![motion::swap(figure.rig.is_empty(), body)])
}

fn gravity(desk: Desk<'_>, physics: FigurePhysics) -> Element {
    let range = FigurePhysics::GRAVITIES;
    let value = desk
        .cloth_draft(Dial::Gravity)
        .unwrap_or(physics.gravity)
        .clamp(*range.start(), *range.end());
    let percent = (value * 100.0).round();
    let readout = text(format!("{percent:.0}%"))
        .caption()
        .no_wrap()
        .odometer(Counting::Value(f64::from(percent)))
        .any();
    labelled(
        tr!("animator.physics.bones.gravity"),
        dial_slider(
            desk,
            Dial::Gravity,
            slider(value).range(range).ticks(MARKS),
            (
                tr!("animator.physics.bones.gravity_least"),
                tr!("animator.physics.bones.gravity_most"),
            ),
            |studio, value| studio.set_bone_gravity(value),
        ),
        Some(readout),
    )
}
