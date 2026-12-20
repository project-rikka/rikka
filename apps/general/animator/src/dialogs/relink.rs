use animator_document::FileKind;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::STAGE;
use crate::animator::{Animator, RelinkBusy, Relinking};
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
    dialog(tr!("animator.relink.title"), body)
        .summary(tr!(
            "animator.relink.summary",
            count = relinking.entries.len() as u64
        ))
        .aside(
            button(text(tr!("animator.relink.search")))
                .ghost()
                .loading(busy == Some(RelinkBusy::Searching))
                .enabled(busy.is_none())
                .on_press(Animator::search_references),
        )
        .cancel(
            tr!("animator.relink.open_without"),
            Animator::open_without_references,
        )
        .accept(
            tr!("animator.relink.apply", count = found as u64),
            Animator::link_references,
        )
        .ready(found > 0 && busy.is_none())
        .width(WIDTH)
        .keyed("animator-relink")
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
            "animator.relink.found",
            path = to.display().to_string().as_str()
        ))
        .caption()
        .color(palette().success),
    };
    row! {
        icon(glyph).extent(Length::px(GLYPH)).color(tone);
        column! {
            text(rikka_format::display_file_name(path)).semibold().no_wrap();
            text(path.display().to_string())
                .caption()
                .muted()
                .no_wrap();
            motion::swap(glyph, status);
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .shrink(1.0);
        button(text(tr!("animator.relink.locate")))
            .small()
            .loading(busy == Some(RelinkBusy::Locating(index)))
            .enabled(busy.is_none())
            .on_press(move |animator: &mut Animator| animator.locate_reference(index));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}
