use rikka_app::prelude::*;

pub(crate) const YELLOW: u32 = 0xF5B800;
pub(crate) const INK: u32 = 0x222222;
const LIKE: u32 = 0xFF4060;
const LINK: u32 = 0x0096FA;

pub(crate) fn mark() -> IconSource {
    MaterialSymbol::VOLUNTEER_ACTIVISM.into()
}

pub(crate) fn accent() -> Color {
    Color::hex(YELLOW)
}

pub(crate) fn on_accent() -> Color {
    Color::hex(INK)
}

pub(crate) fn like() -> Color {
    Color::hex(LIKE)
}

pub(crate) fn link() -> Color {
    Color::hex(LINK)
}
