mod blocks;
mod lines;
mod powerline;

use rikka_terminal_sprites::{Coverage, Sprite};

const CELLS: [(u32, u32); 6] = [(7, 15), (8, 17), (9, 19), (10, 21), (16, 34), (21, 43)];

const OPAQUE: u8 = 250;

fn drawn(glyph: char, (width, height): (u32, u32)) -> Coverage {
    Sprite::of(glyph)
        .unwrap_or_else(|| panic!("{glyph:?} is not a sprite"))
        .draw(width, height)
        .unwrap_or_else(|error| panic!("failed to draw {glyph:?}: {error}"))
}

fn at(coverage: &Coverage, x: u32, y: u32) -> u8 {
    coverage.alpha()[(y * coverage.width() + x) as usize]
}
