use rikka_vector::Result;

use crate::pen::Pen;

const EIGHTHS: f32 = 8.0;

const HALF: u8 = 4;

const LIGHT_SHADE: f32 = 0.25;
const MEDIUM_SHADE: f32 = 0.5;
const DARK_SHADE: f32 = 0.75;

const UPPER_LEFT: u8 = 1;
const UPPER_RIGHT: u8 = 1 << 1;
const LOWER_LEFT: u8 = 1 << 2;
const LOWER_RIGHT: u8 = 1 << 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Block {
    Upper(u8),
    Lower(u8),
    Left(u8),
    Right(u8),
    Quadrants(u8),
    Shade(Shade),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Shade {
    Light,
    Medium,
    Dark,
}

impl Block {
    pub(crate) fn of(glyph: char) -> Option<Block> {
        Some(match glyph {
            '▀' => Block::Upper(HALF),
            '▁'..='█' => Block::Lower(distance('▀', glyph)),
            '▉'..='▏' => Block::Left(distance(glyph, '▐')),
            '▐' => Block::Right(HALF),
            '░' => Block::Shade(Shade::Light),
            '▒' => Block::Shade(Shade::Medium),
            '▓' => Block::Shade(Shade::Dark),
            '▔' => Block::Upper(1),
            '▕' => Block::Right(1),
            '▖' => Block::Quadrants(LOWER_LEFT),
            '▗' => Block::Quadrants(LOWER_RIGHT),
            '▘' => Block::Quadrants(UPPER_LEFT),
            '▙' => Block::Quadrants(UPPER_LEFT | LOWER_LEFT | LOWER_RIGHT),
            '▚' => Block::Quadrants(UPPER_LEFT | LOWER_RIGHT),
            '▛' => Block::Quadrants(UPPER_LEFT | UPPER_RIGHT | LOWER_LEFT),
            '▜' => Block::Quadrants(UPPER_LEFT | UPPER_RIGHT | LOWER_RIGHT),
            '▝' => Block::Quadrants(UPPER_RIGHT),
            '▞' => Block::Quadrants(UPPER_RIGHT | LOWER_LEFT),
            '▟' => Block::Quadrants(UPPER_RIGHT | LOWER_LEFT | LOWER_RIGHT),
            _ => return None,
        })
    }

    pub(crate) fn draw(self, pen: &mut Pen) -> Result<()> {
        let (width, height) = (pen.width(), pen.height());
        match self {
            Block::Upper(eighths) => pen.rect(0.0, 0.0, width, split(height, eighths)),
            Block::Lower(eighths) => pen.rect(0.0, split(height, 8 - eighths), width, height),
            Block::Left(eighths) => pen.rect(0.0, 0.0, split(width, eighths), height),
            Block::Right(eighths) => pen.rect(split(width, 8 - eighths), 0.0, width, height),
            Block::Quadrants(quadrants) => {
                let (middle_x, middle_y) = (split(width, HALF), split(height, HALF));
                let pieces = [
                    (UPPER_LEFT, 0.0, 0.0, middle_x, middle_y),
                    (UPPER_RIGHT, middle_x, 0.0, width, middle_y),
                    (LOWER_LEFT, 0.0, middle_y, middle_x, height),
                    (LOWER_RIGHT, middle_x, middle_y, width, height),
                ];
                for (quadrant, left, top, right, bottom) in pieces {
                    if quadrants & quadrant != 0 {
                        pen.rect(left, top, right, bottom);
                    }
                }
            }
            Block::Shade(shade) => {
                return pen.shade(match shade {
                    Shade::Light => LIGHT_SHADE,
                    Shade::Medium => MEDIUM_SHADE,
                    Shade::Dark => DARK_SHADE,
                });
            }
        }
        Ok(())
    }
}

fn distance(from: char, to: char) -> u8 {
    (u32::from(to) - u32::from(from)) as u8
}

fn split(extent: f32, eighths: u8) -> f32 {
    (extent * f32::from(eighths) / EIGHTHS).round()
}
