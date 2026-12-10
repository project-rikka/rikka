use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::chrome::{anchor_picker, push, section};
use crate::console::Desk;
use crate::vocabulary::{FOV_DEGREES, Section};

const WIDTH: f32 = 196.0;
const FOV_WIDTH: f32 = 52.0;

pub(crate) fn camera(desk: Desk<'_>) -> Element {
    let fov = desk.fov();
    let body = column! {
        row! {
            push(tr!("animator.mmd.camera.reset"))
                .on_press(desk.act(|console| console.reset_camera()))
                .grow(1.0);
            checkbox(desk.perspective())
                .label(text(tr!("animator.mmd.camera.perspective")).caption().no_wrap())
                .control_size(ControlSize::Small)
                .on_toggle(desk.act_with(|console, on: bool| console.set_perspective(on)));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
        text(tr!("animator.mmd.camera.fov")).caption().muted().no_wrap();
        row! {
            slider(fov)
                .range(FOV_DEGREES)
                .step(1.0)
                .control_size(ControlSize::Small)
                .on_change(desk.act_with(|console, degrees: f32| console.set_fov(degrees)))
                .grow(1.0);
            number_field(fov)
                .range(FOV_DEGREES)
                .control_size(ControlSize::Small)
                .on_commit(desk.act_with(|console, degrees: f32| console.set_fov(degrees)))
                .width(FOV_WIDTH);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
        follow(desk);
        push(tr!("animator.mmd.camera.register"))
            .on_press(desk.act(|console| console.register_camera()))
            .tooltip(tr!("animator.mmd.tip.register_camera"))
            .fill_width();
    }
    .gap(Space::TIGHT)
    .fill();
    section(desk, Section::Camera, WIDTH, body)
}

fn follow(desk: Desk<'_>) -> impl View {
    let followed = desk.current_follow();
    column! {
        text(tr!("animator.mmd.camera.follow")).caption().muted().no_wrap();
        anchor_picker(
            desk,
            followed.as_ref(),
            tr!("animator.mmd.camera.no_follow"),
            true,
            |console, anchor| console.follow_bone(anchor),
        )
        .fill_width();
    }
    .gap(Space::NONE)
    .fill_width()
}
