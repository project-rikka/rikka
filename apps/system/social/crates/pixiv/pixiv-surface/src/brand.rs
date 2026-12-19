use rikka_app::prelude::*;

pub(crate) const BLUE: u32 = 0x0096FA;
const BOOKMARK: u32 = 0xFF4060;
const ADULT: u32 = 0xFF4060;
const GROTESQUE: u32 = 0x7B1FA2;
const GOLD: u32 = 0xE8A500;
const SILVER: u32 = 0x9AA4AE;
const BRONZE: u32 = 0xC07A3E;

pub(crate) fn mark() -> IconSource {
    BrandSymbol::PIXIV.into()
}

pub(crate) fn accent() -> Color {
    Color::hex(BLUE)
}

pub(crate) fn bookmark() -> Color {
    Color::hex(BOOKMARK)
}

pub(crate) fn rating(rating: pixiv_api::Rating) -> Color {
    match rating {
        pixiv_api::Rating::R18G => Color::hex(GROTESQUE),
        _ => Color::hex(ADULT),
    }
}

pub(crate) fn medal(rank: usize) -> Color {
    match rank {
        1 => Color::hex(GOLD),
        2 => Color::hex(SILVER),
        3 => Color::hex(BRONZE),
        _ => Color::BLACK.with_alpha(0.6),
    }
}
