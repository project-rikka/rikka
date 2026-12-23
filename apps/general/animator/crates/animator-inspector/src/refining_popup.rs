use animator_refine::{Dial, Preset, Recipe};
use animator_ui::{choice, foldout, heading, labelled, toggle};
use rikka_app::prelude::*;
use rikka_ui::{Anchor, AnchorEdge};
use rikka_widgets::{column, row};

use crate::cards::{CORNER, EDGE, closing};
use crate::refining::{Findings, Refining};
use crate::{Desk, wording};

const POPUP: &str = "animator.refining.popup";
const WIDTH: f32 = 284.0;
const TALLEST: f32 = 300.0;

pub fn refining_popup(desk: Desk<'_>) -> Option<Element> {
    if !desk.controls().refining_open {
        return None;
    }
    let refining = desk.refining()?;
    let close = desk.act(|studio| studio.controls_mut().refining_open = false);
    Some(
        container(
            column! {
                closing(heading(tr!("animator.refine.title")), close);
                body(desk, refining);
            }
            .gap(Space::SNUG)
            .fill_width(),
        )
        .pane()
        .background(palette().surface)
        .border(1.0, palette().outline)
        .radius(Corner::Panel)
        .padding(Inset::all(EDGE))
        .width(WIDTH)
        .build()
        .keyed(POPUP)
        .transition(emerge())
        .anchored(Anchor::new(CORNER, AnchorEdge::BelowStart).offset(EDGE, EDGE)),
    )
}

fn body(desk: Desk<'_>, refining: Refining) -> impl View {
    let recipe = desk.recipe();
    let details = column! {
        if let Some(findings) = refining.findings {
            motion::unfold("findings", comparison(desk, findings));
        }
        adjustments(desk, &recipe);
    }
    .gap(Space::SNUG)
    .fill_width();
    column! {
        presets(desk, &recipe);
        action(desk, refining, &recipe);
        scrollable(details).max_height(TALLEST).fill_width();
    }
    .gap(Space::SNUG)
    .fill_width()
}

fn adjustments(desk: Desk<'_>, recipe: &Recipe) -> Element {
    let open = desk.controls().adjusting_refining;
    let recipe = *recipe;
    let groups = || {
        column! {
            heading(tr!("animator.refine.group.repair"));
            strengths(desk, &recipe, &Dial::REPAIR);
            if desk.knows_body_shape() {
                motion::unfold(
                    "fits",
                    toggle(
                        tr!("animator.refine.fits"),
                        recipe.fits,
                        desk.act_with(move |studio, fits: bool| {
                            studio.set_recipe(recipe.fitting(fits));
                        }),
                    ),
                );
            }
            heading(tr!("animator.refine.group.human"));
            strengths(desk, &recipe, &Dial::HUMAN);
            heading(tr!("animator.refine.group.style"));
            strengths(desk, &recipe, &Dial::STYLE);
        }
        .gap(Space::SNUG)
        .fill_width()
        .any()
    };
    foldout(
        tr!("animator.refine.adjust"),
        open,
        desk.act(move |studio| {
            motion::reshape();
            studio.controls_mut().adjusting_refining = !open;
        }),
        None,
        open.then(groups),
    )
}

fn presets(desk: Desk<'_>, recipe: &Recipe) -> impl View {
    let chosen = recipe.preset();
    grid_of(
        Preset::ALL.len(),
        Preset::ALL.map(|preset| {
            choice(wording::refine_preset(preset), chosen == Some(preset))
                .on_press(desk.act(move |studio| studio.set_recipe(preset.recipe())))
                .fill_width()
        }),
    )
    .gap(Space::TIGHT)
    .fill_width()
}

fn strengths(desk: Desk<'_>, recipe: &Recipe, dials: &[Dial]) -> impl View {
    let recipe = *recipe;
    column_of(dials.iter().map(move |dial| {
        let dial = *dial;
        labelled(
            wording::refine_dial(dial),
            slider(recipe.get(dial))
                .range(dial.range())
                .control_size(ControlSize::Small)
                .on_change(desk.act_with(move |studio, strength: f32| {
                    studio.set_recipe(recipe.with(dial, strength));
                }))
                .fill_width(),
            None,
        )
    }))
    .gap(Space::TIGHT)
    .fill_width()
}

fn action(desk: Desk<'_>, refining: Refining, recipe: &Recipe) -> Element {
    match refining.running {
        Some(share) => motion::swap(
            "running",
            row! {
                progress(share).grow(1.0);
                button(text(tr!("animator.refine.stop")).caption())
                    .small()
                    .ghost()
                    .focusless()
                    .on_press(desk.act(move |studio| studio.stop_refining()));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width(),
        ),
        None => {
            let is_current = refining
                .findings
                .is_some_and(|findings| findings.is_current);
            let label = match refining.findings {
                Some(_) => tr!("animator.refine.again"),
                None => tr!("animator.refine.run"),
            };
            motion::swap(
                ("ready", refining.findings.is_some()),
                button(text(label))
                    .primary()
                    .focusless()
                    .enabled(!is_current && !recipe.is_neutral())
                    .on_press(desk.act(move |studio| studio.refine_motion()))
                    .fill_width(),
            )
        }
    }
}

fn comparison(desk: Desk<'_>, findings: Findings) -> impl View {
    column! {
        toggle(
            tr!("animator.refine.show_original"),
            findings.shows_original,
            desk.act_with(move |studio, on: bool| studio.show_original(on)),
        );
        button(text(tr!("animator.refine.restore")).caption())
            .small()
            .ghost()
            .focusless()
            .on_press(desk.act(move |studio| studio.restore_original()))
            .fill_width();
    }
    .gap(Space::SNUG)
    .fill_width()
}
