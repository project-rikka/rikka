use rikka_app::prelude::*;

const SKY: u32 = 0x1D9BF0;
const REPOST: u32 = 0x00BA7C;
const LIKE: u32 = 0xF91880;
const GOLD: u32 = 0xE2B719;
const GOVERNMENT: u32 = 0x829AAB;

pub(crate) fn outlined(content: impl View) -> Container {
    container(content)
        .padding(Inset::all(Space::NORMAL))
        .border(1.0, palette().outline)
        .radius(Corner::Panel)
}

pub(crate) fn mark() -> IconSource {
    BrandSymbol::X_TWITTER.into()
}

pub(crate) fn accent() -> Color {
    Color::hex(SKY)
}

pub(crate) fn repost() -> Color {
    Color::hex(REPOST)
}

pub(crate) fn like() -> Color {
    Color::hex(LIKE)
}

pub(crate) fn gold() -> Color {
    Color::hex(GOLD)
}

pub(crate) fn government() -> Color {
    Color::hex(GOVERNMENT)
}
