use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use video_editor_project::MediaId;

use super::draft::{Busy, Entry, Link, Relinking};
use crate::editor::VideoEditor;
use crate::view::STAGE;
use crate::wording;

const WIDTH: f32 = 560.0;
const LIST: f32 = 320.0;
const GLYPH: f32 = 20.0;

pub(crate) fn sheet(relinking: &Relinking) -> Vec<Element> {
    let busy = relinking.busy;
    let found = relinking.relinks().len();
    let entries: Vec<Element> = relinking
        .entries
        .iter()
        .map(|entry| entry_row(entry, busy).build())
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
    dialog(tr!("video-editor.relink.title"), body)
        .summary(tr!(
            "video-editor.relink.summary",
            count = relinking.entries.len()
        ))
        .aside(
            button(text(tr!("video-editor.relink.search")))
                .ghost()
                .loading(busy == Some(Busy::Searching))
                .enabled(busy.is_none())
                .on_press(VideoEditor::search_media),
        )
        .cancel(
            tr!("video-editor.relink.keep_offline"),
            VideoEditor::close_relink,
        )
        .accept(
            tr!("video-editor.relink.apply", count = found),
            VideoEditor::relink_found,
        )
        .ready(found > 0 && busy.is_none())
        .width(WIDTH)
        .keyed("video-editor-relink")
        .centered_on(STAGE)
        .with_scrim()
}

fn entry_row(entry: &Entry, busy: Option<Busy>) -> impl View {
    let media: MediaId = entry.media;
    let (glyph, tone) = match entry.link {
        Link::Missing => (MaterialSymbol::LINK_OFF, palette().danger),
        Link::Found(_) => (MaterialSymbol::CHECK_CIRCLE, palette().success),
        Link::Refused { .. } => (MaterialSymbol::ERROR, palette().warning),
    };
    let status = match &entry.link {
        Link::Missing => text(tr!("video-editor.relink.uses", count = entry.uses))
            .caption()
            .muted(),
        Link::Found(to) => text(tr!(
            "video-editor.relink.found",
            path = &to.path().display().to_string()
        ))
        .caption()
        .color(palette().success),
        Link::Refused { path, reason } => text(tr!(
            "video-editor.relink.refused",
            name = &wording::file_name(path),
            reason = &reason.to_string()
        ))
        .caption()
        .color(palette().warning),
    };
    row! {
        icon(glyph).extent(Length::px(GLYPH)).color(tone);
        column! {
            text(entry.original.name()).semibold().no_wrap();
            text(entry.original.path().display().to_string())
                .caption()
                .muted()
                .no_wrap();
            motion::swap(glyph, status);
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .shrink(1.0);
        button(text(tr!("video-editor.relink.locate")))
            .small()
            .loading(busy == Some(Busy::Locating(media)))
            .enabled(busy.is_none())
            .on_press(move |editor: &mut VideoEditor| editor.locate_media(media));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}
