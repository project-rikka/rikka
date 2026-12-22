use animator_hold::{Grip, Holder, MAX_EASE};
use animator_ui::{labelled, toggle};
use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::{Desk, HoldChange, HoldDial, Listed};

const GLYPH: f32 = 16.0;
const REACH: (f32, f32) = (0.01, 0.25);
const EASE: (f32, f32) = (0.0, MAX_EASE as f32);
const GRIPS: [Grip; 2] = [Grip::Grasp, Grip::Touch];

pub(super) fn holds(desk: Desk<'_>, listed: &[Listed]) -> impl View {
    column_of(
        listed
            .iter()
            .map(|entry| motion::unfold(entry.id, hold(desk, entry))),
    )
    .gap(Space::SNUG)
    .fill_width()
}

fn hold(desk: Desk<'_>, listed: &Listed) -> impl View {
    let hold = listed.id;
    let (symbol, holder) = match listed.hold.holder {
        Holder::Hand(side) => (
            MaterialSymbol::BACK_HAND,
            animator_ui::holding_hand_label(side),
        ),
        Holder::Pin { .. } => (MaterialSymbol::PUSH_PIN, tr!("animator.hold.pin")),
    };
    let action = match listed.holding {
        true => motion::swap(
            "release",
            button(text(tr!("animator.hold.release")).caption().no_wrap())
                .small()
                .secondary()
                .focusless()
                .on_press(desk.act(move |studio| {
                    if let Some(id) = studio.subject_figure() {
                        studio.release_hold(id, hold);
                    }
                })),
        ),
        false => motion::swap(
            "delete",
            button(icon(MaterialSymbol::DELETE).extent(Length::px(GLYPH)))
                .icon_only()
                .small()
                .ghost()
                .focusless()
                .on_press(desk.act(move |studio| {
                    if let Some(id) = studio.subject_figure() {
                        studio.drop_hold(id, hold);
                    }
                }))
                .tooltip(tr!("animator.tip.delete_hold")),
        ),
    };
    let mut rows = Vec::new();
    if listed.hold.hand().is_some() {
        rows.push(grips(desk, listed).any());
    }
    rows.push(
        toggle(
            tr!("animator.hold.loosens"),
            listed.hold.loosens,
            desk.act_with(move |studio, loosens: bool| {
                studio.change_hold(hold, HoldChange::Loosens(loosens));
            }),
        )
        .any(),
    );
    if listed.hold.grip == Grip::Grasp {
        rows.push(motion::unfold(
            "reach",
            dial(
                desk,
                listed,
                HoldDial::Reach,
                tr!("animator.hold.reach"),
                REACH,
            ),
        ));
    }
    rows.push(
        dial(
            desk,
            listed,
            HoldDial::Ease,
            tr!("animator.hold.ease"),
            EASE,
        )
        .any(),
    );
    column! {
        row_of([
            icon(symbol).extent(Length::px(GLYPH)).any(),
            text(holder).no_wrap().any(),
            text(listed.owner.clone())
                .caption()
                .color(palette().text_muted)
                .no_wrap()
                .grow(1.0)
                .any(),
            action.any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
        column_of(rows).gap(Space::TIGHT).fill_width();
    }
    .gap(Space::TIGHT)
    .fill_width()
}

fn grips(desk: Desk<'_>, listed: &Listed) -> impl View {
    let hold = listed.id;
    let chosen = GRIPS.iter().position(|grip| *grip == listed.hold.grip);
    segmented(chosen.unwrap_or_default())
        .segments([tr!("animator.hold.grasp"), tr!("animator.hold.touch")])
        .control_size(ControlSize::Small)
        .on_select(desk.act_with(move |studio, chosen: usize| {
            if let Some(grip) = GRIPS.get(chosen) {
                studio.change_hold(hold, HoldChange::Grip(*grip));
            }
        }))
        .fill_width()
}

fn dial(
    desk: Desk<'_>,
    listed: &Listed,
    dial: HoldDial,
    label: Label,
    (least, most): (f32, f32),
) -> impl View {
    let hold = listed.id;
    let control = slider(desk.hold_dial(listed, dial).clamp(least, most)).range(least..=most);
    let control = match dial {
        HoldDial::Ease => control.step(1.0),
        HoldDial::Reach => control,
    };
    labelled(
        label,
        control
            .control_size(ControlSize::Small)
            .on_change(desk.act_with(move |studio, value: f32| {
                studio.draft_hold(hold, dial, value);
            }))
            .on_commit(desk.act_with(move |studio, value: f32| {
                studio.apply_hold(hold, dial, value);
            }))
            .fill_width(),
        None,
    )
}
