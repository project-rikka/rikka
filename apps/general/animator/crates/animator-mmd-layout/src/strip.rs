use rikka_app::prelude::*;

use crate::console::Desk;
use crate::vocabulary::Section;
use crate::{accessory, bone, camera, curve, facial, light, model, play, shadow, view};

pub const STRIP_HEIGHT: f32 = 204.0;

pub fn strip(desk: Desk<'_>) -> impl View {
    let stand = desk.stand();
    let sections: Vec<Element> = Section::of(stand)
        .iter()
        .map(|section| match section {
            Section::Curve => curve::curve(desk),
            Section::Model => model::model(desk),
            Section::Bone => bone::bone(desk),
            Section::Facial => facial::facial(desk),
            Section::Camera => camera::camera(desk),
            Section::Light => light::light(desk),
            Section::Shadow => shadow::shadow(desk),
            Section::Accessory => accessory::accessory(desk),
            Section::View => view::view(desk),
            Section::Play => play::play(desk),
        })
        .collect();
    container(
        row_of(sections)
            .gap(Space::TIGHT)
            .padding(Inset::all(4.0))
            .height(STRIP_HEIGHT),
    )
    .fill_width()
    .height(STRIP_HEIGHT)
    .clipped()
}
