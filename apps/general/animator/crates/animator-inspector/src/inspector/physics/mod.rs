mod bones;
mod depth;
mod garment;
mod pieces;
mod tuning;

use animator_cast::Figure;
use animator_cloth::{Brush, PhysicsMode, Tool};
use animator_ui::{fold, folding, framed, labelled};
use rikka_app::prelude::*;
use rikka_physics_tailor::Quality;

use crate::{Desk, Reach, wording};

const GLYPH: f32 = 16.0;
const QUALITIES: [Quality; 3] = [Quality::Low, Quality::Medium, Quality::High];

pub(super) fn physics(desk: Desk<'_>) -> Element {
    let mut parts = vec![simulation(desk)];
    if let Some(figure) = desk.chosen_figure() {
        parts.push(motion::unfold("header", header(desk, figure)));
        match figure.physics.mode {
            PhysicsMode::Mesh => {
                parts.extend(tuning::figure(desk).map(|tuning| motion::unfold("tuning", tuning)));
                parts.push(motion::unfold("pieces", pieces::pieces(desk, figure)));
                parts.extend(garment::garment(desk));
                parts.push(motion::unfold("painting", painting(desk)));
            }
            PhysicsMode::Bones => parts.push(motion::unfold("bones", bones::bones(desk, figure))),
        }
    }
    column_of(parts).gap(Space::SNUG).fill_width().any()
}

fn simulation(desk: Desk<'_>) -> Element {
    let on = desk.is_physics_enabled();
    let reset = action(MaterialSymbol::RESTART_ALT, tr!("animator.physics.reset"))
        .ghost()
        .enabled(desk.is_physics_enabled() && !desk.cast().figures().is_empty())
        .on_press(desk.act(move |studio| studio.reset_physics()));
    framed(vec![
        row_of([
            text(tr!("animator.physics.title")).bold().no_wrap().any(),
            spacer().grow(1.0).any(),
            reset.any(),
            switch(on)
                .control_size(ControlSize::Small)
                .on_toggle(desk.act_with(move |studio, on: bool| studio.set_physics(on)))
                .any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width()
        .any(),
        quality(desk),
    ])
}

fn header(desk: Desk<'_>, figure: &Figure) -> Element {
    let mut title = vec![
        text(figure.name.clone()).bold().no_wrap().any(),
        spacer().grow(1.0).any(),
    ];
    if figure.physics.mode == PhysicsMode::Mesh {
        let save = action(MaterialSymbol::SAVE, tr!("animator.cloth.save"))
            .enabled(desk.can_save_cloth())
            .on_press(desk.act(move |studio| studio.save_cloth()));
        title.push(motion::swap("save", save));
    }
    let chosen = PhysicsMode::ALL
        .iter()
        .position(|mode| *mode == figure.physics.mode);
    let modes = segmented(chosen.unwrap_or(0))
        .segments(PhysicsMode::ALL.map(wording::physics_mode))
        .control_size(ControlSize::Small)
        .focusless()
        .on_select(desk.act_with(move |studio, index: usize| {
            if let Some(mode) = PhysicsMode::ALL.get(index) {
                motion::reshape();
                studio.set_physics_mode(*mode);
            }
        }))
        .fill_width();
    column_of([
        row_of(title)
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width()
            .any(),
        labelled(tr!("animator.physics.mode.title"), modes, None),
    ])
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn quality(desk: Desk<'_>) -> Element {
    let chosen = QUALITIES
        .iter()
        .position(|quality| *quality == desk.cloth_quality());
    labelled(
        tr!("animator.cloth.quality.title"),
        segmented(chosen.unwrap_or(QUALITIES.len() - 1))
            .segments(QUALITIES.map(wording::quality))
            .control_size(ControlSize::Small)
            .focusless()
            .on_select(desk.act_with(move |studio, index: usize| {
                if let Some(quality) = QUALITIES.get(index) {
                    studio.set_cloth_quality(*quality);
                }
            }))
            .fill_width()
            .any(),
        None,
    )
}

fn painting(desk: Desk<'_>) -> Element {
    let open = desk.controls().painting;
    let toggle = fold(open).ghost().on_press(desk.act(move |studio| {
        motion::reshape();
        studio.show_painting(!open);
    }));
    let mut heading = vec![
        toggle.any(),
        text(tr!("animator.physics.painting"))
            .bold()
            .no_wrap()
            .any(),
        spacer().grow(1.0).any(),
    ];
    if open {
        heading.push(motion::swap(
            "redetect",
            action(MaterialSymbol::RESTART_ALT, tr!("animator.cloth.redetect"))
                .ghost()
                .on_press(desk.act(move |studio| studio.redetect())),
        ));
    }
    let heading = row_of(heading)
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width()
        .any();
    let body = open.then(|| column_of(brush(desk)).gap(Space::TIGHT).fill_width().any());
    folding(heading, body)
}

fn brush(desk: Desk<'_>) -> Vec<Element> {
    let current = desk.controls().brush;
    let chosen = Tool::ALL.iter().position(|tool| *tool == current.tool);
    let mut parts = vec![
        segmented(chosen.unwrap_or(0))
            .segments(Tool::ALL.map(wording::brush))
            .control_size(ControlSize::Small)
            .focusless()
            .on_select(desk.act_with(move |studio, index: usize| {
                if let Some(tool) = Tool::ALL.get(index) {
                    studio.controls_mut().brush.tool = *tool;
                }
            }))
            .fill_width()
            .any(),
        amount(
            desk.reach(),
            tr!("animator.cloth.radius"),
            current.radius,
            Brush::RADII,
            |brush, value| brush.radius = value,
        ),
        labelled(
            tr!("animator.cloth.mirror"),
            row_of([
                switch(current.mirror)
                    .control_size(ControlSize::Small)
                    .on_toggle(desk.act_with(move |studio, on: bool| {
                        studio.controls_mut().brush.mirror = on;
                    }))
                    .any(),
                spacer().grow(1.0).any(),
            ])
            .fill_width()
            .any(),
            None,
        ),
    ];
    if current.tool == Tool::Spread {
        parts.push(motion::unfold(
            "spread",
            amount(
                desk.reach(),
                tr!("animator.cloth.spread"),
                current.spread,
                Brush::SPREADS,
                |brush, value| brush.spread = value,
            ),
        ));
        parts.push(motion::unfold(
            "strength",
            amount(
                desk.reach(),
                tr!("animator.cloth.strength"),
                current.strength,
                Brush::STRENGTHS,
                |brush, value| brush.strength = value,
            ),
        ));
    }
    parts
}

fn action(symbol: MaterialSymbol, label: Label) -> Button {
    button(
        row_of([
            icon(symbol).extent(Length::px(GLYPH)).any(),
            text(label).no_wrap().any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .small()
    .focusless()
}

fn amount(
    reach: Reach,
    label: Label,
    value: f32,
    range: std::ops::RangeInclusive<f32>,
    set: fn(&mut Brush, f32),
) -> Element {
    labelled(
        label,
        slider(value.clamp(*range.start(), *range.end()))
            .range(range)
            .control_size(ControlSize::Small)
            .on_change(reach.act_with(move |studio, value: f32| {
                set(&mut studio.controls_mut().brush, value);
            }))
            .fill_width()
            .any(),
        None,
    )
}
