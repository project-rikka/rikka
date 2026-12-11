use std::sync::Arc;

use animator_cast::{PropRole, Subject};
use animator_motion::Take;
use animator_ui::{fold, glyph, slot_label};
use animator_wardrobe::{Garment, Outfit, Part, Slot, Wardrobe};
use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::{Desk, Reach};

const GLYPH: f32 = 16.0;
const INDENT: f32 = 24.0;
const SLOT_WIDTH: f32 = 112.0;
const RESTING: f32 = 0.35;

struct Facts<'a> {
    id: Subject,
    wardrobe: &'a Wardrobe,
    outfit: &'a Outfit,
    frame: u32,
}

struct Shown {
    names: Vec<String>,
    shown: usize,
    here: bool,
    keyed: bool,
}

impl Facts<'_> {
    fn shown<'n>(&self, names: impl IntoIterator<Item = &'n str>) -> Shown {
        let names: Vec<String> = names.into_iter().map(str::to_owned).collect();
        let at = self.frame as f32;
        Shown {
            shown: names
                .iter()
                .filter(|name| self.outfit.is_shown(name, at))
                .count(),
            here: names
                .iter()
                .all(|name| self.outfit.keys.key(name.as_str(), self.frame).is_some()),
            keyed: names.iter().any(|name| self.outfit.is_keyed(name)),
            names,
        }
    }
}

fn worn(desk: Desk<'_>, id: Subject) -> Option<(Arc<Wardrobe>, Arc<Take>)> {
    match id {
        Subject::Figure(figure) => {
            let figure = desk.cast().figure(figure)?;
            Some((Arc::clone(&figure.wardrobe), Arc::clone(&figure.take)))
        }
        _ => {
            let prop = desk.prop_of(PropRole::of(id)?)?;
            Some((Arc::clone(&prop.wardrobe), Arc::clone(&prop.take)))
        }
    }
}

pub(super) fn wardrobe(desk: Desk<'_>) -> Option<Element> {
    let id = desk.subject()?;
    let (wardrobe, take) = worn(desk, id)?;
    if wardrobe.is_empty() {
        return None;
    }
    let open = desk.controls().wardrobe_open;
    let body = open.then(|| {
        let facts = Facts {
            id,
            wardrobe: &wardrobe,
            outfit: &take.outfit,
            frame: desk.transport().frame(),
        };
        column_of(
            wardrobe
                .parts(&take.outfit)
                .iter()
                .flat_map(|part| part_rows(desk, &facts, part)),
        )
        .gap(Space::NONE)
        .padding(Inset::edges(
            Space::TIGHT,
            Space::NONE,
            Space::NONE,
            Space::NONE,
        ))
        .fill_width()
        .any()
    });
    Some(
        column_of([
            header(desk.reach(), open),
            collapsible(body).fill_width().any(),
        ])
        .fill_width()
        .any(),
    )
}

fn header(reach: Reach, open: bool) -> Element {
    button(
        row! {
            twistie(open, GLYPH, palette().text);
            text(tr!("animator.wardrobe.title")).bold().no_wrap();
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .ghost()
    .small()
    .focusless()
    .on_press(reach.act(move |studio| {
        motion::reshape();
        studio.controls_mut().wardrobe_open = !open;
    }))
    .any()
}

fn part_rows(desk: Desk<'_>, facts: &Facts<'_>, part: &Part<'_>) -> Vec<Element> {
    let slot = part.slot;
    let open = desk.controls().open_slots.contains(&slot);
    let shown = facts.shown(part.names());
    let total = shown.names.len();
    let mixed = (shown.shown > 0 && shown.shown < total).then(|| {
        text(format!("{}/{total}", shown.shown))
            .caption()
            .muted()
            .any()
    });
    let opener = fold(open)
        .ghost()
        .on_press(desk.act(move |studio| {
            motion::reshape();
            let slots = &mut studio.controls_mut().open_slots;
            if !slots.remove(&slot) {
                slots.insert(slot);
            }
        }))
        .any();
    let label = text(slot_label(slot)).no_wrap().grow(1.0).any();
    let mut parts = vec![opener, label];
    parts.extend(mixed);
    parts.extend(super::garment::take_off_menu(
        desk,
        facts.id,
        part,
        shown.shown > 0,
    ));
    parts.extend(controls(desk.reach(), facts.id, shown));
    let mut rows = vec![line(desk.reach(), facts.id, part.names(), parts)];
    if open {
        rows.extend(part.garments.iter().map(|garment| {
            motion::unfold(
                format!("{}/{}", slot.id(), garment.name),
                garment_row(desk, facts, garment),
            )
        }));
    }
    rows
}

fn garment_row(desk: Desk<'_>, facts: &Facts<'_>, garment: &Garment) -> Element {
    let shown = facts.shown([garment.name.as_str()]);
    let slot = facts.wardrobe.slot_of(garment, facts.outfit);
    let id = facts.id;
    let material = garment.name.clone();
    let picker = combo(Slot::ALL.iter().position(|candidate| *candidate == slot))
        .options(Slot::ALL.map(slot_label))
        .on_select(desk.act_with(move |studio, index: usize| {
            if let Some(slot) = Slot::ALL.get(index) {
                motion::reshape();
                studio.assign_slot(id, &material, *slot);
            }
        }))
        .focusless()
        .control_size(ControlSize::Small)
        .width(SLOT_WIDTH)
        .any();
    let mut parts = vec![
        spacer().width(INDENT).any(),
        text(garment.name.clone())
            .caption()
            .no_wrap()
            .grow(1.0)
            .any(),
        picker,
    ];
    parts.extend(controls(desk.reach(), id, shown));
    line(desk.reach(), id, [garment.name.as_str()], parts)
}

fn controls(reach: Reach, id: Subject, shown: Shown) -> [Element; 2] {
    let Shown {
        names,
        shown,
        here,
        keyed,
    } = shown;
    let keying = names.clone();
    let key = glyph(MaterialSymbol::DIAMOND)
        .on_press(reach.act(move |studio| studio.toggle_outfit_keys(id, &keying)));
    let key = match (here, keyed) {
        (true, _) => key.primary().any(),
        (false, true) => key.secondary().any(),
        (false, false) => key.ghost().opacity(RESTING).any(),
    };
    let key = key.tooltip(match here {
        true => tr!("animator.tip.remove_key"),
        false => tr!("animator.tip.key"),
    });
    let toggle = switch(shown > 0)
        .control_size(ControlSize::Small)
        .on_toggle(reach.act_with(move |studio, on: bool| {
            studio.show_garments(id, &names, on);
        }))
        .any()
        .tooltip(match keyed {
            true => tr!("animator.wardrobe.keyed_tip"),
            false => tr!("animator.wardrobe.resting_tip"),
        });
    [key, toggle]
}

fn line<'n>(
    reach: Reach,
    id: Subject,
    names: impl IntoIterator<Item = &'n str>,
    parts: Vec<Element>,
) -> Element {
    let names: Vec<String> = names.into_iter().map(str::to_owned).collect();
    container(
        row_of(parts)
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width(),
    )
    .on_hover(reach.act_with(move |studio, hovered: bool| {
        let lit: &[String] = match hovered {
            true => &names,
            false => &[],
        };
        studio.highlight_garments(id, lit);
    }))
    .fill_width()
    .any()
}
