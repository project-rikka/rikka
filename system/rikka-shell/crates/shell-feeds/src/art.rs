use rikka_mpris::{Art, Track};
use rikka_theme::Corner;
use rikka_ui::{Element, ImageSource, Length, MaterialSymbol, Styled, View, palette};
use rikka_widgets::{ImageFit, container, icon, image};

pub const BLANK_SYMBOL: f32 = 0.55;

const LONGEST_SIDE: u32 = 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Cover {
    Picture(ImageSource),
    Blank,
}

#[must_use]
pub fn cover(track: Option<&Track>) -> Cover {
    match track.and_then(|track| track.art.as_ref()) {
        Some(Art::File(path)) => {
            Cover::Picture(ImageSource::file(path.as_path()).no_larger_than(LONGEST_SIDE))
        }
        Some(Art::Web(_)) | None => Cover::Blank,
    }
}

pub fn art(track: Option<&Track>, side: f32, corner: Corner) -> Element {
    match cover(track) {
        Cover::Picture(source) => image(source)
            .fit(ImageFit::Cover)
            .radius(corner)
            .width(Length::px(side))
            .height(Length::px(side))
            .build(),
        Cover::Blank => container(
            icon(MaterialSymbol::MUSIC_NOTE)
                .extent(Length::px(side * BLANK_SYMBOL))
                .color(palette().text_muted),
        )
        .center()
        .background(palette().surface_variant)
        .radius(corner)
        .width(Length::px(side))
        .height(Length::px(side))
        .build(),
    }
}
