use animator_ui::CurveEditor;
use rikka_app::prelude::*;
use rikka_model::mmd::VmdCurve;
use rikka_widgets::{column, row};

use crate::chrome::{push, section};
use crate::console::Desk;
use crate::vocabulary::Section;
use crate::wording;

const WIDTH: f32 = 252.0;
const PLOT: f32 = 128.0;
const SIDE: f32 = 104.0;

pub(crate) fn curve(desk: Desk<'_>) -> Element {
    let channels = desk.channels();
    let linked = desk.controls().linked && channels.len() > 1;
    let chosen = match linked {
        true => Some(channels.len()),
        false => channels
            .iter()
            .position(|channel| *channel == desk.channel()),
    };
    let mut options: Vec<Label> = channels
        .iter()
        .map(|channel| wording::channel(*channel))
        .collect();
    if channels.len() > 1 {
        options.push(tr!("animator.mmd.channel.all"));
    }
    let count = channels.len();
    let body = row! {
        Element::new(CurveEditor::new(
            desk.shown_curve(),
            desk.act_with(|console, curve: VmdCurve| console.bend(curve)),
        ))
        .width(PLOT)
        .height(PLOT + 16.0);
        column! {
            combo(chosen)
                .options(options)
                .control_size(ControlSize::Small)
                .focusless()
                .on_select(desk.act_with(move |console, index: usize| {
                    let linked = index >= count;
                    console.controls_mut().linked = linked;
                    if !linked {
                        console.choose_channel(index);
                    }
                }))
                .fill_width();
            checkbox(desk.mmd().auto_curve)
                .label(text(tr!("animator.mmd.curve.auto")).caption().no_wrap())
                .control_size(ControlSize::Small)
                .on_toggle(desk.act_with(|console, on: bool| console.mmd_mut().auto_curve = on))
                .tooltip(tr!("animator.mmd.tip.auto_curve"));
            spacer().grow(1.0);
            push(tr!("animator.mmd.curve.copy"))
                .on_press(desk.act(|console| console.copy_curve()))
                .fill_width();
            push(tr!("animator.mmd.curve.paste"))
                .enabled(desk.has_copied_curve())
                .on_press(desk.act(|console| console.paste_curve()))
                .fill_width();
            push(tr!("animator.mmd.curve.linear"))
                .on_press(desk.act(|console| console.flatten_curve()))
                .fill_width();
        }
        .gap(Space::TIGHT)
        .width(SIDE)
        .fill_height();
    }
    .gap(Space::SNUG)
    .fill();
    section(desk, Section::Curve, WIDTH, body)
}
