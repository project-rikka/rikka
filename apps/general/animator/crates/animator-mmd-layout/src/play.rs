use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::chrome::{frame_field, latch, section};
use crate::console::{Console, Desk};
use crate::vocabulary::{Section, Shortcut};

const WIDTH: f32 = 204.0;
const FIELD_WIDTH: f32 = 64.0;

pub(crate) fn play(desk: Desk<'_>) -> Element {
    let transport = desk.transport();
    let playing = transport.is_playing();
    let (start, stop) = desk.play_span();
    let body = column! {
        row! {
            latch(
                match playing {
                    true => tr!("animator.mmd.play.stop"),
                    false => tr!("animator.mmd.play.play"),
                },
                playing,
            )
            .enabled(transport.length() > 0.0)
            .on_press(desk.act(|console| console.play_pause()))
            .tooltip(
                Tooltip::new(tr!("animator.mmd.tip.play"))
                    .shortcut(desk.shortcut(Shortcut::PlayPause)),
            )
            .grow(1.0);
            checkbox(transport.repeats())
                .label(text(tr!("animator.mmd.play.repeat")).caption().no_wrap())
                .control_size(ControlSize::Small)
                .on_toggle(desk.act_with(|console, _: bool| console.toggle_repeat()));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
        bound(
            desk,
            tr!("animator.mmd.play.start"),
            start,
            |console, frame| console.set_play_start(frame),
        );
        bound(
            desk,
            tr!("animator.mmd.play.stop_frame"),
            stop,
            |console, frame| console.set_play_stop(frame),
        );
        spacer().grow(1.0);
        row! {
            text(tr!("animator.mmd.play.volume")).caption().muted().no_wrap();
            slider(transport.monitor_volume())
                .range(0.0..=1.0)
                .control_size(ControlSize::Small)
                .on_change(desk.act_with(|console, volume: f32| console.set_volume(volume)))
                .grow(1.0);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::TIGHT)
    .fill();
    section(desk, Section::Play, WIDTH, body)
}

fn bound(
    desk: Desk<'_>,
    label: Label,
    frame: Option<u32>,
    set: fn(&mut dyn Console, Option<u32>),
) -> impl View {
    let held = frame.unwrap_or(0);
    row! {
        checkbox(frame.is_some())
            .label(text(label).caption().no_wrap())
            .control_size(ControlSize::Small)
            .on_toggle(desk.act_with(move |console, on: bool| {
                set(console, on.then_some(held));
            }))
            .grow(1.0);
        frame_field(frame)
            .enabled(frame.is_some())
            .on_commit(desk.act_with(move |console, value: f32| {
                set(console, Some(value.max(0.0).round() as u32));
            }))
            .width(FIELD_WIDTH);
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
}
