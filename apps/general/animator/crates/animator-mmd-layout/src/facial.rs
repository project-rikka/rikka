use animator_body::Panel;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::chrome::{nav, section};
use crate::console::Desk;
use crate::vocabulary::{PANELS, Section};
use crate::wording;

const WIDTH: f32 = 360.0;
const NAME_WIDTH: f32 = 34.0;
const VALUE_WIDTH: f32 = 54.0;

pub(crate) fn facial(desk: Desk<'_>) -> Element {
    let cells: Vec<Element> = PANELS.iter().map(|panel| cell(desk, *panel)).collect();
    let mut cells = cells.into_iter();
    let mut rows = Vec::new();
    while let (Some(first), second) = (cells.next(), cells.next()) {
        let mut row = vec![first];
        row.extend(second);
        rows.push(row_of(row).gap(Space::SNUG).fill_width().grow(1.0).any());
    }
    let body = column_of(rows).gap(Space::TIGHT).fill();
    section(desk, Section::Facial, WIDTH, body)
}

fn cell(desk: Desk<'_>, panel: Panel) -> Element {
    let morphs: Vec<String> = desk
        .chosen_faces()
        .map(|faces| {
            faces
                .morphs()
                .iter()
                .filter(|morph| morph.panel() == Some(panel))
                .map(|morph| morph.name().to_owned())
                .collect()
        })
        .unwrap_or_default();
    let chosen = desk
        .mmd()
        .facial(panel)
        .map(str::to_owned)
        .filter(|morph| morphs.contains(morph))
        .or_else(|| morphs.first().cloned());
    let index = chosen
        .as_ref()
        .and_then(|morph| morphs.iter().position(|held| held == morph));
    let weight = chosen
        .as_deref()
        .map_or(0.0, |morph| desk.morph_weight(morph));
    let present = chosen.is_some();
    let step = |by: isize| {
        let names = morphs.clone();
        desk.act(move |console| {
            if names.is_empty() {
                return;
            }
            let at = index.map_or(0, |at| at as isize + by);
            let at = at.rem_euclid(names.len() as isize) as usize;
            console.mmd_mut().choose_facial(panel, names[at].clone());
        })
    };
    let names = morphs.clone();
    let slid = chosen.clone();
    let typed = chosen.clone();
    let registered = chosen.clone();
    column! {
        row! {
            text(wording::panel(panel))
                .caption()
                .muted()
                .no_wrap()
                .width(NAME_WIDTH);
            nav(MaterialSymbol::CHEVRON_LEFT)
                .enabled(present)
                .on_press(step(-1));
            combo(index)
                .options(morphs.iter().map(|morph| Label::from(morph.as_str())))
                .placeholder(tr!("animator.mmd.facial.none"))
                .control_size(ControlSize::Small)
                .focusless()
                .enabled(present)
                .on_select(desk.act_with(move |console, at: usize| {
                    if let Some(morph) = names.get(at) {
                        console.mmd_mut().choose_facial(panel, morph.clone());
                    }
                }))
                .grow(1.0);
            nav(MaterialSymbol::CHEVRON_RIGHT)
                .enabled(present)
                .on_press(step(1));
        }
        .gap(Space::NONE)
        .align_items(Align::Center)
        .fill_width();
        row! {
            slider(weight)
                .range(0.0..=1.0)
                .control_size(ControlSize::Small)
                .enabled(present)
                .on_change(desk.act_with(move |console, weight: f32| {
                    if let Some(morph) = &slid {
                        console.set_morphs(std::slice::from_ref(morph), weight);
                    }
                }))
                .grow(1.0);
            number_field(weight)
                .range(0.0..=1.0)
                .step(0.01)
                .decimals(3)
                .control_size(ControlSize::Small)
                .enabled(present)
                .on_commit(desk.act_with(move |console, weight: f32| {
                    if let Some(morph) = &typed {
                        console.set_morphs(std::slice::from_ref(morph), weight);
                    }
                }))
                .width(VALUE_WIDTH);
            nav(MaterialSymbol::ADD_DIAMOND)
                .enabled(present)
                .on_press(desk.act(move |console| {
                    if let Some(morph) = &registered {
                        console.register_morph(morph);
                    }
                }))
                .tooltip(tr!("animator.mmd.facial.register"));
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::NONE)
    .grow(1.0)
    .any()
}
