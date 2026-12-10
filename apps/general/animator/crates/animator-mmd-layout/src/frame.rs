use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::chrome::{frame_field, nav, push};
use crate::console::Desk;
use crate::vocabulary::{KeyRange, Stand};
use crate::wording;

const FRAME_WIDTH: f32 = 72.0;
const RANGE_WIDTH: f32 = 132.0;
const SUBJECT_WIDTH: f32 = 168.0;

pub fn frame_header(desk: Desk<'_>) -> impl View {
    let reach = desk.reach();
    let transport = desk.transport().clone();
    let frame = live_observed(move || {
        frame_field(Some(transport.frame()))
            .on_commit(reach.act_with(|console, frame: f32| {
                console.go_to(frame.max(0.0).round() as u32);
            }))
            .width(FRAME_WIDTH)
    });
    let heading = match desk.stand() {
        Stand::Model => {
            let heading = desk.heading();
            motion::swap(heading.clone(), text(heading).caption().muted().no_wrap())
                .shrink(1.0)
                .any()
        }
        Stand::Camera => combo(desk.camera_subject())
            .options(desk.camera_subjects().into_iter().map(Label::from))
            .control_size(ControlSize::Small)
            .focusless()
            .on_select(desk.act_with(|console, index: usize| {
                console.choose_camera_subject(index);
            }))
            .width(SUBJECT_WIDTH)
            .any(),
    };
    column! {
        row! {
            text(tr!("animator.mmd.frame.title")).caption().bold().no_wrap();
            spacer().grow(1.0);
            heading;
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
        row! {
            push(tr!("animator.mmd.frame.undo"))
                .enabled(desk.can_undo())
                .on_press(desk.act(|console| console.undo()));
            push(tr!("animator.mmd.frame.redo"))
                .enabled(desk.can_redo())
                .on_press(desk.act(|console| console.redo()));
        }
        .gap(Space::TIGHT)
        .justify(Justify::Center)
        .fill_width();
        row! {
            nav(MaterialSymbol::FIRST_PAGE)
                .on_press(desk.act(|console| console.go_to_edge(false)))
                .tooltip(tr!("animator.mmd.tip.go_to_start"));
            spacer().grow(1.0);
            nav(MaterialSymbol::SKIP_PREVIOUS)
                .on_press(desk.act(|console| console.go_to_key(false)))
                .tooltip(tr!("animator.mmd.tip.previous_key"));
            nav(MaterialSymbol::CHEVRON_LEFT)
                .on_press(desk.act(|console| console.step(-1)))
                .tooltip(tr!("animator.mmd.tip.previous_frame"));
            frame;
            nav(MaterialSymbol::CHEVRON_RIGHT)
                .on_press(desk.act(|console| console.step(1)))
                .tooltip(tr!("animator.mmd.tip.next_frame"));
            nav(MaterialSymbol::SKIP_NEXT)
                .on_press(desk.act(|console| console.go_to_key(true)))
                .tooltip(tr!("animator.mmd.tip.next_key"));
            spacer().grow(1.0);
            nav(MaterialSymbol::LAST_PAGE)
                .on_press(desk.act(|console| console.go_to_edge(true)))
                .tooltip(tr!("animator.mmd.tip.go_to_end"));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::TIGHT)
    .padding(Inset::xy(8.0, 6.0))
    .fill_width()
}

pub fn frame_footer(desk: Desk<'_>) -> impl View {
    let picks = desk.has_picks();
    let controls = desk.mmd();
    let chosen = KeyRange::ALL
        .iter()
        .position(|held| *held == controls.range);
    column! {
            row! {
                push(tr!("animator.mmd.frame.copy"))
                    .enabled(picks)
                    .on_press(desk.act(|console| console.copy_keys()));
                push(tr!("animator.mmd.frame.paste"))
                    .enabled(desk.can_paste_keys())
                    .on_press(desk.act(|console| console.paste_keys(false)));
                push(tr!("animator.mmd.frame.mirrored_paste"))
                    .enabled(desk.can_paste_keys())
                    .on_press(desk.act(|console| console.paste_keys(true)))
                    .tooltip(tr!("animator.mmd.tip.mirrored_paste"));
                push(tr!("animator.mmd.frame.column"))
                    .on_press(desk.act(|console| console.pick_column()))
                    .tooltip(tr!("animator.mmd.tip.column"));
                push(tr!("animator.mmd.frame.delete"))
                    .enabled(picks)
                    .on_press(desk.act(|console| console.delete_keys()));
            }
            .gap(Space::TIGHT)
            .fill_width();
            row! {
                combo(chosen)
                    .options(KeyRange::ALL.map(wording::range))
                    .control_size(ControlSize::Small)
                    .focusless()
                    .on_select(desk.act_with(|console, index: usize| {
                        if let Some(range) = KeyRange::ALL.get(index) {
                            console.mmd_mut().range = *range;
                        }
                    }))
                    .width(RANGE_WIDTH);
                frame_field(Some(controls.range_from))
                    .on_commit(desk.act_with(|console, frame: f32| {
                        console.mmd_mut().range_from = frame.max(0.0).round() as u32;
                    }))
                    .width(FRAME_WIDTH);
                text("～").caption().muted();
                frame_field(Some(controls.range_to))
                    .on_commit(desk.act_with(|console, frame: f32| {
                        console.mmd_mut().range_to = frame.max(0.0).round() as u32;
                    }))
                    .width(FRAME_WIDTH);
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width();
            row! {
                push(tr!("animator.mmd.frame.now"))
                    .on_press(desk.act(|console| console.show_now()))
                    .tooltip(tr!("animator.mmd.tip.now"));
                spacer().grow(1.0);
                push(tr!("animator.mmd.frame.pick_range"))
                    .on_press(desk.act(|console| {
                        let controls = console.mmd();
                        let (range, from, to) =
                            (controls.range, controls.range_from, controls.range_to);
                        console.pick_range(range, from.min(to), from.max(to));
                    }));
                push(tr!("animator.mmd.frame.scale"))
                    .on_press(desk.act(|console| console.open_scaling()))
                    .tooltip(tr!("animator.mmd.tip.scale"));
            }
            .gap(Space::TIGHT)
            .fill_width();
    }
    .gap(Space::TIGHT)
    .padding(Inset::xy(8.0, 6.0))
    .fill_width()
}
