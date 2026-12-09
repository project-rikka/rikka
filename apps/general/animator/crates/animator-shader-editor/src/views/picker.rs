use animator_effects::{Family, Recipe, family_key, recipes};
use animator_look::GraphRef;
use rikka_app::prelude::*;
use rikka_fuzzy::{Haystack, Needle, Score};
use rikka_widgets::column;

use crate::traits::{Desk, Reach};
use crate::views::stack::family_icon;

pub(crate) const ADD: &str = "animator-shader-add";
const KEY: &str = "animator-shader-picker";
const WIDTH: f32 = 360.0;
const LIST: f32 = 360.0;
const ROW: f32 = 52.0;
const GLYPH: f32 = 20.0;

fn offered(at: &GraphRef, family: Option<Family>, query: &str) -> Vec<&'static Recipe> {
    let kind = at.kind();
    let needle = Needle::new(query.trim());
    let mut found: Vec<(Option<Score>, &'static Recipe)> = recipes()
        .iter()
        .filter(|recipe| recipe.graph() == kind && !recipe.is_base())
        .filter(|recipe| family.is_none_or(|family| recipe.family == family))
        .filter_map(|recipe| {
            if query.trim().is_empty() {
                return Some((None, recipe));
            }
            let title = tr!(&recipe.title_key()).to_string();
            let score = [title.as_str(), recipe.title, recipe.id]
                .into_iter()
                .filter_map(|haystack| needle.find(&Haystack::new(haystack)))
                .max()?;
            Some((Some(score), recipe))
        })
        .collect();
    match query.trim().is_empty() {
        true => found.sort_by_key(|(_, recipe)| recipe.family),
        false => found.sort_by_key(|(score, _)| std::cmp::Reverse(*score)),
    }
    found.into_iter().map(|(_, recipe)| recipe).collect()
}

fn row(reach: Reach, recipe: &'static Recipe) -> Element {
    container(
        row_of([
            icon(family_icon(Some(recipe.family)))
                .extent(Length::px(GLYPH))
                .any(),
            column_of([
                text(tr!(&recipe.title_key())).no_wrap().any(),
                text(tr!(&recipe.summary_key()))
                    .caption()
                    .muted()
                    .no_wrap()
                    .any(),
            ])
            .gap(Space::NONE)
            .grow(1.0)
            .any(),
        ])
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
    .on_hover(reach.act_with(move |studio, hovered: bool| {
        studio.preview_effect(hovered.then_some(recipe));
    }))
    .padding(Inset::xy(10.0, 4.0))
    .height(ROW)
    .fill_width()
    .any()
}

pub(crate) fn picker(desk: Desk<'_>, at: &GraphRef) -> Option<Element> {
    let adding = desk.shader().adding.as_ref()?;
    let offered = offered(at, adding.family, &adding.query.text());
    let families: Vec<Family> = Family::of(at.kind()).collect();
    let chosen = adding
        .family
        .and_then(|family| families.iter().position(|held| *held == family))
        .map_or(0, |at| at + 1);
    let labels: Vec<String> = std::iter::once(tr!("animator.shader.all_families").to_string())
        .chain(
            families
                .iter()
                .map(|family| tr!(&family_key(*family)).to_string()),
        )
        .collect();
    let filter = combo(Some(chosen))
        .options(labels)
        .on_select(desk.act_with(move |studio, index: usize| {
            studio.filter_adding(
                index
                    .checked_sub(1)
                    .and_then(|at| families.get(at).copied()),
            );
        }))
        .focusless()
        .control_size(ControlSize::Small)
        .fill_width();
    let first = offered.first().copied();
    let search = search_field(&adding.query)
        .placeholder(tr!("animator.shader.find_effect"))
        .control_size(ControlSize::Small)
        .autofocus(true)
        .on_change(desk.act(|studio| studio.preview_effect(None)))
        .on_submit(desk.act(move |studio| {
            if let Some(recipe) = first {
                studio.add_effect(recipe);
            }
        }))
        .fill_width();
    let count = offered.len();
    let shown = offered.clone();
    let reach = desk.reach();
    let list = lazy_column(count, move |slot| row(reach, shown[slot.index]))
        .lit(true)
        .on_select({
            let offered = offered.clone();
            desk.act_with(move |studio, index: usize| {
                studio.preview_effect(offered.get(index).copied());
            })
        })
        .on_activate({
            let offered = offered.clone();
            desk.act_with(move |studio, index: usize| {
                if let Some(recipe) = offered.get(index).copied() {
                    studio.add_effect(recipe);
                }
            })
        })
        .activates_on_press(true)
        .height(LIST)
        .fill_width();
    let content = column! {
        search;
        filter;
        list;
    }
    .gap(Space::SNUG)
    .padding(Inset::all(10.0))
    .width(WIDTH);
    Some(
        popover(content)
            .on_dismiss(desk.act(|studio| studio.close_adding()))
            .build()
            .keyed(KEY)
            .anchored(Anchor::above(ADD)),
    )
}
