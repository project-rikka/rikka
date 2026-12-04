mod blocks;
mod boxes;
mod braille;
mod pen;
mod powerline;

pub use rikka_vector::{Error, Result};

pub use crate::pen::Coverage;

use crate::blocks::Block;
use crate::boxes::Line;
use crate::braille::Dots;
use crate::pen::Pen;
use crate::powerline::Separator;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sprite(Kind);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Line(Line),
    Block(Block),
    Braille(Dots),
    Powerline(Separator),
}

impl Sprite {
    #[must_use]
    pub fn of(glyph: char) -> Option<Sprite> {
        let kind = Line::of(glyph)
            .map(Kind::Line)
            .or_else(|| Block::of(glyph).map(Kind::Block))
            .or_else(|| Dots::of(glyph).map(Kind::Braille))
            .or_else(|| Separator::of(glyph).map(Kind::Powerline))?;
        Some(Sprite(kind))
    }

    pub fn draw(self, width: u32, height: u32) -> Result<Coverage> {
        let mut pen = Pen::new(width, height);
        match self.0 {
            Kind::Line(line) => line.draw(&mut pen)?,
            Kind::Block(block) => block.draw(&mut pen)?,
            Kind::Braille(dots) => dots.draw(&mut pen),
            Kind::Powerline(separator) => separator.draw(&mut pen)?,
        }
        pen.finish()
    }
}
