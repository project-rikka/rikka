use animate_document::FileKind;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::STAGE;
use crate::animate::{Animate, RelinkBusy, Relinking};
use crate::wording;

const WIDTH: f32 = 560.0;
const LIST: f32 = 320.0;
const GLYPH: f32 = 20.0;

pub(super) fn sheet(relinking: &Relinking) -> Vec<Element> {
    let busy = relinking.busy;
    let found = relinking.found();
    let entries: Vec<Element> = relinking
        .entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            entry_row(
                index,
                &entry.reference.path,
                entry.reference.kind,
                entry.found.as_deref(),
                busy,
            )
            .build()
        })
        .collect();
    let body = column! {
        scrollable(column_of(entries).gap(Space::NORMAL).fill_width())
            .max_height(LIST)
            .fill_width();
        collapsible(relinking.note.as_ref().map(|note| {
            text(note.clone()).caption().muted().fill_width()
        }))
        .lead(Space::ROOMY)
        .fill_width();
    }
    .fill_width();
    dialog(tr!("animate.relink.title"), body)
        .summary(tr!(
            "animate.relink.summary",
            count = relinking.entries.len() as u64
        ))
        .aside(
            button(text(tr!("animate.relink.search")))
                .ghost()
                .loading(busy == Some(RelinkBusy::Searching))
                .enabled(busy.is_none())
                .on_press(Animate::search_references),
        )
        .cancel(
            tr!("animate.relink.open_without"),
            Animate::open_without_references,
        )
        .accept(
            tr!("animate.relink.apply", count = found as u64),
            Animate::link_references,
        )
        .ready(found > 0 && busy.is_none())
        .width(WIDTH)
        .keyed("animate-relink")
        .centered_on(STAGE)
        .with_scrim()
}

fn entry_row(
    index: usize,
    path: &std::path::Path,
    kind: FileKind,
    found: Option<&std::path::Path>,
    busy: Option<RelinkBusy>,
) -> impl View {
    let (glyph, tone) = match found {
        None => (MaterialSymbol::LINK_OFF, palette().danger),
        Some(_) => (MaterialSymbol::CHECK_CIRCLE, palette().success),
    };
    let status = match found {
        None => text(wording::file_kind(kind)).caption().muted(),
        Some(to) => text(tr!(
            "animate.relink.found",
            path = to.display().to_string().as_str()
        ))
        .caption()
        .color(palette().success),
    };
    row! {
        icon(glyph).extent(Length::px(GLYPH)).color(tone);
        column! {
            text(wording::file_name(path)).semibold().no_wrap();
            text(path.display().to_string())
                .caption()
                .muted()
                .no_wrap();
            motion::swap(glyph, status);
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .shrink(1.0);
        button(text(tr!("animate.relink.locate")))
            .small()
            .loading(busy == Some(RelinkBusy::Locating(index)))
            .enabled(busy.is_none())
            .on_press(move |animate: &mut Animate| animate.locate_reference(index));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}
