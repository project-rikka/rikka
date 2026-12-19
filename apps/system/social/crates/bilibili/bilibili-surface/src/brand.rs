use rikka_app::prelude::*;

pub(crate) const PINK: u32 = 0xFB7299;
const BLUE: u32 = 0x00AEEC;
const GOLD: u32 = 0xFFB027;

pub(crate) fn mark() -> IconSource {
    BrandSymbol::BILIBILI.into()
}

pub(crate) fn accent() -> Color {
    Color::hex(PINK)
}

pub(crate) fn link() -> Color {
    Color::hex(BLUE)
}

pub(crate) fn coin() -> Color {
    Color::hex(GOLD)
}

pub(crate) fn danmaku_color(rgb: u32) -> Color {
    Color::hex(rgb & 0x00FF_FFFF)
}
