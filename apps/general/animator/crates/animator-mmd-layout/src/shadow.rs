use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::chrome::{push, section};
use crate::console::Desk;
use crate::vocabulary::{Section, SelfShadow, ShadowMode};
use crate::wording;

const WIDTH: f32 = 188.0;
const VALUE_WIDTH: f32 = 60.0;

pub(crate) fn shadow(desk: Desk<'_>) -> Element {
    let shadow = desk.self_shadow();
    let mode = ShadowMode::ALL
        .iter()
        .position(|held| *held == shadow.mode)
        .unwrap_or(0);
    let body = column! {
        segmented(mode)
            .segments(ShadowMode::ALL.map(wording::shadow_mode))
            .control_size(ControlSize::Small)
            .focusless()
            .on_select(desk.act_with(|console, index: usize| {
                if let Some(mode) = ShadowMode::ALL.get(index) {
                    let shadow = console.self_shadow();
                    console.set_self_shadow(SelfShadow { mode: *mode, ..shadow });
                }
            }))
            .fill_width();
        text(tr!("animator.mmd.shadow.range")).caption().muted().no_wrap();
        row! {
            slider(shadow.range)
                .range(SelfShadow::RANGE)
                .step(1.0)
                .control_size(ControlSize::Small)
                .enabled(shadow.mode != ShadowMode::Off)
                .on_change(desk.act_with(|console, range: f32| {
                    let shadow = console.self_shadow();
                    console.set_self_shadow(SelfShadow { range, ..shadow });
                }))
                .grow(1.0);
            number_field(shadow.range)
                .range(SelfShadow::RANGE)
                .control_size(ControlSize::Small)
                .enabled(shadow.mode != ShadowMode::Off)
                .on_commit(desk.act_with(|console, range: f32| {
                    let shadow = console.self_shadow();
                    console.set_self_shadow(SelfShadow { range, ..shadow });
                }))
                .width(VALUE_WIDTH);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
        row! {
            text(tr!("animator.mmd.shadow.fine")).caption().muted().no_wrap();
            spacer().grow(1.0);
            text(tr!("animator.mmd.shadow.wide")).caption().muted().no_wrap();
        }
        .fill_width();
        spacer().grow(1.0);
        push(tr!("animator.mmd.shadow.register"))
            .on_press(desk.act(|console| console.register_self_shadow()))
            .fill_width();
    }
    .gap(Space::TIGHT)
    .fill();
    section(desk, Section::Shadow, WIDTH, body)
}
