mod expression;
mod eyes;
mod face;
mod hand;
mod holds;
mod joint;
mod mouth;
mod pad;

use animator_body::Expression;
use animator_hold::Holder;
use animator_motion::PoseSample;
use animator_ui::glyph;
use rikka_app::prelude::*;
use rikka_ui::{Anchor, AnchorEdge};
use rikka_widgets::{column, row};

use crate::{Card, Desk, Listed, Reach};

const STACK: &str = "animator.cards.stack";

pub const CORNER: &str = "animator.cards.corner";
const WIDTH: f32 = 288.0;
pub(crate) const EDGE: f32 = 12.0;

pub fn cards(desk: Desk<'_>) -> Option<Element> {
    if !desk.is_easy_mode() || desk.transport().is_playing() {
        return None;
    }
    let (pins, hands): (Vec<Listed>, Vec<Listed>) = desk
        .listed_holds()
        .into_iter()
        .partition(|listed| matches!(listed.hold.holder, Holder::Pin { .. }));
    let mut stack = Vec::new();
    let posed = desk.chosen_body().cloned().zip(desk.sampled_now());
    if let (Some(handle), Some((body, pose_sample))) = (desk.focused_joint(), &posed) {
        stack.push(motion::unfold(
            "joint",
            joint::joint(desk, body, pose_sample, handle),
        ));
    }
    if let (Some(card), Some((body, pose_sample))) = (desk.card(), posed) {
        stack.push(match card {
            Card::Face(tab) => motion::unfold("face", face::face(desk, &body, &pose_sample, tab)),
            Card::Hand(side) => {
                let hand_holds: Vec<Listed> = hands
                    .into_iter()
                    .filter(|listed| listed.hold.holder == Holder::Hand(side))
                    .collect();
                motion::unfold("hand", hand::hand(desk, &pose_sample, side, &hand_holds))
            }
        });
    }
    if !pins.is_empty() {
        let pinned = frame(title(tr!("animator.hold.pins")), holds::holds(desk, &pins));
        stack.push(motion::unfold("pins", pinned));
    }
    if stack.is_empty() {
        return None;
    }
    Some(
        column_of(stack)
            .gap(Space::SNUG)
            .width(WIDTH)
            .build()
            .keyed(STACK)
            .transition(emerge())
            .anchored(Anchor::new(CORNER, AnchorEdge::BelowEnd).offset(-EDGE, EDGE)),
    )
}

fn unit_slider(value: f32) -> Slider {
    slider(value)
        .range(0.0..=1.0)
        .control_size(ControlSize::Small)
}

fn amount(reach: Reach, value: f32, set: impl Fn(&mut PoseSample, f32) + 'static) -> impl View {
    unit_slider(value)
        .on_change(reach.act_with(move |studio, value: f32| {
            studio.touch_with(&mut |pose_sample| set(pose_sample, value));
        }))
        .fill_width()
}

fn strength(reach: Reach, expression: Expression, value: f32) -> impl View {
    unit_slider(value)
        .on_change(reach.act_with(move |studio, value: f32| {
            studio.express(&mut |faces, weights| faces.express(weights, expression, value));
        }))
        .fill_width()
}

fn title(label: Label) -> Text {
    text(label).bold().no_wrap()
}

fn card(reach: Reach, label: Label, body: impl View) -> impl View {
    closable(
        title(label),
        reach.act(|studio| studio.open_card(None)),
        body,
    )
}

fn closable(heading: impl View, close: Handler<()>, body: impl View) -> impl View {
    frame(closing(heading, close), body)
}

pub(crate) fn closing(heading: impl View, close: Handler<()>) -> impl View {
    row! {
        container(heading).grow(1.0);
        glyph(MaterialSymbol::CLOSE)
            .ghost()
            .on_press(close)
            .tooltip(tr!("animator.tip.close"));
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
}

fn frame(header: impl View, body: impl View) -> impl View {
    let palette = palette();
    container(
        column! {
            header;
            body;
        }
        .gap(Space::SNUG)
        .fill_width(),
    )
    .background(palette.surface)
    .border(1.0, palette.outline)
    .radius(Corner::Panel)
    .padding(Inset::all(EDGE))
    .fill_width()
}
