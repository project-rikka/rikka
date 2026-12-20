use std::path::PathBuf;

use rikka_ui::text::text;
use rikka_ui::{
    Align, Element, Length, MaterialSymbol, Space, Styled, TextStyled, View, skip_view, tr,
};
use rikka_widgets::{button, column, icon, progress, row};
use social_download::{Entry, Status};

const GLYPH: f32 = 18.0;

#[must_use]
pub fn open_folder_button(folder: PathBuf) -> Element {
    button(
        row! {
            icon(MaterialSymbol::FOLDER_OPEN).extent(Length::px(GLYPH));
            text(tr!("social.downloads.open-folder")).label();
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .secondary()
    .on_press(move || {
        let opened = std::fs::create_dir_all(&folder)
            .map_err(|error| error.to_string())
            .and_then(|()| {
                rikka_open::open(&folder.to_string_lossy()).map_err(|error| error.to_string())
            });
        if let Err(error) = opened {
            tracing::warn!("failed to open the downloads folder: {error}");
        }
        skip_view();
    })
    .any()
}

#[must_use]
pub fn line<Subject, Hub: 'static>(
    entry: &Entry<Subject>,
    picture: Element,
    title: String,
    cancel: fn(&mut Hub, u64),
    forget: fn(&mut Hub, u64),
) -> Element {
    let id = entry.id;
    let status: Element = match &entry.status {
        Status::Preparing => text(tr!("social.downloads.preparing"))
            .caption()
            .muted()
            .any(),
        Status::Saving(fraction) => column! {
            progress(*fraction).fill_width();
            text(format!("{:.0}%", fraction * 100.0)).caption().muted().tabular();
        }
        .gap(Space::HAIR)
        .fill_width()
        .any(),
        Status::Saved(path) => text(path.display().to_string()).caption().muted().any(),
        Status::Failed(reason) => text(reason.clone()).caption().danger().any(),
        Status::Cancelled => text(tr!("social.downloads.cancelled"))
            .caption()
            .muted()
            .any(),
    };
    let close = move || {
        button(icon(MaterialSymbol::CLOSE).extent(Length::px(GLYPH)))
            .ghost()
            .icon_only()
            .on_press(move |hub: &mut Hub| forget(hub, id))
            .tooltip(tr!("social.downloads.remove"))
    };
    let action: Element = match &entry.status {
        Status::Preparing | Status::Saving(_) => button(text(tr!("social.downloads.cancel")))
            .secondary()
            .on_press(move |hub: &mut Hub| cancel(hub, id))
            .any(),
        Status::Saved(path) => {
            let file = path.clone();
            row! {
                button(text(tr!("social.downloads.play")))
                    .primary()
                    .on_press(move || {
                        if let Err(error) = rikka_open::open(&file.to_string_lossy()) {
                            tracing::warn!("failed to open {}: {error}", file.display());
                        }
                        skip_view();
                    });
                close();
            }
            .gap(Space::TIGHT)
            .any()
        }
        Status::Failed(_) | Status::Cancelled => close().any(),
    };
    row! {
        picture;
        column! {
            text(title).label().semibold();
            status;
        }
        .gap(Space::TIGHT)
        .grow(1.0)
        .min_width(0.0);
        action;
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .fill_width()
    .any()
}
