use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_rk3d::{Owner, PartRef};
use rikka_ui::hash_of;
use rikka_widgets::{column, row};

use crate::modeler::Modeler;

const ROW: f32 = 44.0;
const GLYPH: f32 = 18.0;

struct Row {
    place: PartRef,
    name: Label,
    home: Label,
    triangles: usize,
    is_edited: bool,
}

/// Every part of the model. A press chooses one, a second one edits its mesh.
pub(crate) fn list(modeler: &Modeler) -> impl View {
    let Some(document) = modeler.document() else {
        return status_page(MaterialSymbol::CATEGORY, tr!("modeler.empty")).any();
    };
    let edited = modeler.editing.as_ref().map(|one| one.session.place());
    let rows: Rc<[Row]> = document
        .parts()
        .map(|(place, part)| Row {
            name: Label::from(part.definition.name.as_str()),
            home: match &place.owner {
                Owner::Body => tr!("modeler.home.body"),
                Owner::Outfit(key) => document
                    .outfits
                    .get(key)
                    .map(|outfit| Label::from(outfit.definition.name.as_str()))
                    .unwrap_or_default(),
            },
            triangles: part.mesh.triangle_count(),
            is_edited: edited == Some(&place),
            place,
        })
        .collect();
    if rows.is_empty() {
        return status_page(MaterialSymbol::CATEGORY, tr!("modeler.no_parts")).any();
    }
    let chosen = modeler.chosen.as_ref();
    let chosen = rows.iter().position(|row| Some(&row.place) == chosen);
    let named = Rc::clone(&rows);
    lazy_column(rows.len(), move |slot| line(&rows[slot.index]))
        .uniform(ROW)
        .selected(chosen)
        .lit(true)
        .focusable(false)
        .named(move |at| hash_of(named[at].place.to_string()))
        .padding(Space::TIGHT)
        .fill()
        .any()
}

fn line(part: &Row) -> Element {
    let place = part.place.clone();
    let symbol = match part.is_edited {
        true => MaterialSymbol::EDIT,
        false => MaterialSymbol::CATEGORY,
    };
    let ink = match part.is_edited {
        true => palette().accent,
        false => palette().text_muted,
    };
    let face = row! {
        icon(symbol).extent(Length::px(GLYPH)).color(ink);
        column! {
            text(part.name.clone()).no_wrap();
            text(part.home.clone()).caption().muted().no_wrap();
        }
        .shrink(1.0);
        spacer().grow(1.0);
        text(part.triangles.to_string()).caption().muted().tabular();
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width();
    container(face)
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .radius(Corner::Item)
        .on_press(move |modeler: &mut Modeler| modeler.choose(place.clone()))
        .focusless()
        .height(ROW)
        .fill_width()
        .any()
}
