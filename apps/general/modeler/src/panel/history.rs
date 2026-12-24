use std::sync::Arc;

use modeler_assistant::{HistoryOrder, Order, Travel};
use modeler_workshop::{Author, Entry, VersionId};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::modeler::Modeler;

const ROW: f32 = 46.0;
const GLYPH: f32 = 18.0;
const ASIDE: f32 = 0.5;

fn order(action: Travel, index: VersionId) -> Order {
    Order::History(HistoryOrder {
        action,
        steps: None,
        index: Some(index),
        to: None,
        part: None,
    })
}

fn line_to(entries: &[Entry], current: VersionId) -> Vec<VersionId> {
    let parent = |id: &VersionId| {
        let entry = entries.iter().find(|entry| entry.id == *id)?;
        entry.parent
    };
    std::iter::successors(Some(current), parent).collect()
}

/// Every version, the latest first. Versions beside the way to the current one are dimmed.
pub(crate) fn list(modeler: &Modeler) -> impl View {
    let Some(shown) = &modeler.shown else {
        return status_page(MaterialSymbol::HISTORY, tr!("modeler.empty")).any();
    };
    let entries = Arc::clone(&shown.history);
    let current = shown.current;
    let line = line_to(&entries, current);
    let count = entries.len();
    let chosen = entries.iter().rev().position(|entry| entry.id == current);
    let named = Arc::clone(&entries);
    lazy_column(count, move |slot| {
        let entry = &entries[count - 1 - slot.index];
        version(entry, entry.id == current, line.contains(&entry.id))
    })
    .uniform(ROW)
    .selected(chosen)
    .lit(true)
    .focusable(false)
    .reveals(chosen)
    .named(move |at| u64::from(named[count - 1 - at].id))
    .padding(Space::TIGHT)
    .fill()
    .any()
}

fn version(entry: &Entry, is_current: bool, is_on_line: bool) -> Element {
    let id = entry.id;
    let (symbol, author) = match entry.author {
        Author::Person => (MaterialSymbol::PERSON, tr!("modeler.author.person")),
        Author::Agent => (MaterialSymbol::SMART_TOY, tr!("modeler.author.agent")),
    };
    let ink = match is_current {
        true => palette().accent,
        false => palette().text_muted,
    };
    let told = match entry.parent {
        Some(parent) if parent + 1 != id => {
            tr!(
                "modeler.history.from",
                author = author.as_str(),
                id = parent
            )
        }
        _ => author,
    };
    let can_take_back = is_on_line && !is_current && entry.parent.is_some();
    let face = row! {
        icon(symbol).extent(Length::px(GLYPH)).color(ink);
        column! {
            text(entry.name.clone()).no_wrap();
            text(told).caption().muted().no_wrap();
        }
        .shrink(1.0);
        spacer().grow(1.0);
        if entry.is_saved {
            icon(MaterialSymbol::SAVE)
                .extent(Length::px(GLYPH))
                .color(palette().text_muted);
        }
        if can_take_back {
            button(icon(MaterialSymbol::UNDO))
                .ghost()
                .small()
                .icon_only()
                .focusless()
                .on_press(move |modeler: &mut Modeler| {
                    modeler.order(order(Travel::TakeBack, id), |_, _| {});
                })
                .tooltip(tr!("modeler.history.take_back"));
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width();
    container(face)
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .radius(Corner::Item)
        .on_press(move |modeler: &mut Modeler| {
            modeler.order(order(Travel::Revisit, id), |_, _| {});
        })
        .focusless()
        .height(ROW)
        .fill_width()
        .opacity(if is_on_line { 1.0 } else { ASIDE })
        .animate(Motion::Standard)
        .any()
}
