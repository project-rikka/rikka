use rikka_app::prelude::*;

const BLURPLE: u32 = 0x5865F2;

pub fn mark() -> IconSource {
    BrandSymbol::DISCORD.into()
}

pub fn blurple() -> Color {
    Color::hex(BLURPLE)
}
