use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::chrome::{latch, push, section};
use crate::console::Desk;
use crate::vocabulary::{Section, Tracking, Viewpoint};
use crate::wording;

const WIDTH: f32 = 176.0;

pub(crate) fn view(desk: Desk<'_>) -> Element {
    let grid: Vec<Element> = Viewpoint::GRID
        .iter()
        .map(|line| {
            row_of(line.iter().map(|viewpoint| {
                let viewpoint = *viewpoint;
                push(wording::viewpoint(viewpoint))
                    .on_press(desk.act(move |console| console.view_from(viewpoint)))
                    .grow(1.0)
            }))
            .gap(Space::TIGHT)
            .fill_width()
            .any()
        })
        .collect();
    let tracking = desk.mmd().tracking;
    let track = |label: Label, target: Tracking| {
        latch(label, tracking == Some(target))
            .on_press(desk.act(move |console| {
                let next = match console.mmd().tracking == Some(target) {
                    true => None,
                    false => Some(target),
                };
                console.track(next);
            }))
            .grow(1.0)
    };
    let body = column! {
        column_of(grid).gap(Space::TIGHT).fill_width();
        spacer().grow(1.0);
        text(tr!("animator.mmd.view.track")).caption().muted().no_wrap();
        row_of([
            track(tr!("animator.mmd.view.model"), Tracking::Model).any(),
            track(tr!("animator.mmd.view.bone"), Tracking::Bone).any(),
        ])
        .gap(Space::TIGHT)
        .fill_width();
    }
    .gap(Space::TIGHT)
    .fill();
    section(desk, Section::View, WIDTH, body)
}
