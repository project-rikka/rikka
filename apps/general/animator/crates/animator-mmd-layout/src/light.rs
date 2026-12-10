use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::chrome::{caption, push, section};
use crate::console::{Console, Desk};
use crate::vocabulary::Section;

const WIDTH: f32 = 212.0;
const VALUE_WIDTH: f32 = 52.0;

pub(crate) fn light(desk: Desk<'_>) -> Element {
    let lamp = desk.lamp();
    let mut rows: Vec<Element> = Vec::new();
    for (at, label) in [
        tr!("animator.mmd.light.red"),
        tr!("animator.mmd.light.green"),
        tr!("animator.mmd.light.blue"),
    ]
    .into_iter()
    .enumerate()
    {
        let value = f32::from(lamp.color[at]);
        let set = move |console: &mut dyn Console, value: f32| {
            let mut lamp = console.lamp();
            lamp.color[at] = value.round().clamp(0.0, 255.0) as u8;
            console.set_lamp(lamp);
        };
        rows.push(level(desk, label, value, 0.0..=255.0, 0, set));
    }
    for (at, label) in [
        tr!("animator.mmd.light.x"),
        tr!("animator.mmd.light.y"),
        tr!("animator.mmd.light.z"),
    ]
    .into_iter()
    .enumerate()
    {
        let set = move |console: &mut dyn Console, value: f32| {
            let mut lamp = console.lamp();
            lamp.direction[at] = value.clamp(-1.0, 1.0);
            console.set_lamp(lamp);
        };
        rows.push(level(desk, label, lamp.direction[at], -1.0..=1.0, 2, set));
    }
    rows.push(
        row! {
            push(tr!("animator.mmd.light.register"))
                .on_press(desk.act(|console| console.register_lamp()))
                .grow(1.0);
            push(tr!("animator.mmd.light.reset"))
                .on_press(desk.act(|console| console.reset_lamp()))
                .tooltip(tr!("animator.mmd.tip.reset_light"))
                .grow(1.0);
        }
        .gap(Space::TIGHT)
        .fill_width()
        .any(),
    );
    let swatch = container(spacer())
        .background(lamp.tint())
        .radius(Corner::Item)
        .height(4.0)
        .fill_width();
    let body = column! {
        swatch;
        column_of(rows).gap(Space::NONE).fill_width();
    }
    .gap(Space::TIGHT)
    .fill();
    section(desk, Section::Light, WIDTH, body)
}

fn level(
    desk: Desk<'_>,
    label: Label,
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    decimals: u8,
    set: impl Fn(&mut dyn Console, f32) + Copy + 'static,
) -> Element {
    let step = match decimals {
        0 => 1.0,
        _ => 0.01,
    };
    row! {
        caption(label);
        slider(value)
            .range(range.clone())
            .step(step)
            .control_size(ControlSize::Small)
            .on_change(desk.act_with(move |console, value: f32| set(console, value)))
            .grow(1.0);
        number_field(value)
            .range(range)
            .step(step)
            .decimals(decimals)
            .control_size(ControlSize::Small)
            .on_commit(desk.act_with(move |console, value: f32| set(console, value)))
            .width(VALUE_WIDTH);
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
    .any()
}
