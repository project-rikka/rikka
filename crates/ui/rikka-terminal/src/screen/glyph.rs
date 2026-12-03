use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use rikka_terminal_sprites::Sprite;
use rikka_types::{Color, Rect};
use rikka_ui::text::TextRun;
use rikka_ui::{IconFont, IconSpec, ImageSource, PaintCtx};

const KEPT_SPRITES: usize = 4096;

const PRIVATE_USE: [std::ops::RangeInclusive<char>; 3] = [
    '\u{e000}'..='\u{f8ff}',
    '\u{f0000}'..='\u{ffffd}',
    '\u{100000}'..='\u{10fffd}',
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Glyph {
    Text(TextRun),
    Sprite(Sprite),
    Icon(IconSpec),
}

pub(crate) enum Special {
    Sprite(Sprite),
    Symbol(char),
}

impl Special {
    pub(crate) fn of(text: &str) -> Option<Special> {
        let mut characters = text.chars();
        let (Some(single), None) = (characters.next(), characters.next()) else {
            return None;
        };
        if let Some(sprite) = Sprite::of(single) {
            return Some(Special::Sprite(sprite));
        }
        let symbol = PRIVATE_USE.iter().any(|range| range.contains(&single))
            && IconFont::NerdSymbols.covers(single);
        symbol.then_some(Special::Symbol(single))
    }
}

pub(crate) fn symbol(glyph: char, size: f32) -> Glyph {
    Glyph::Icon(IconSpec::new(glyph, size).font(IconFont::NerdSymbols))
}

impl Glyph {
    pub(crate) fn draw(&self, ctx: &mut PaintCtx<'_>, rect: Rect, color: Color) {
        match self {
            Glyph::Text(run) => ctx.draw_text(rect, run.clone(), color),
            Glyph::Icon(spec) => ctx.draw_icon(rect, *spec, color),
            Glyph::Sprite(sprite) => {
                let snapped = ctx.snap_rect(rect);
                let width = (snapped.width() * ctx.scale()).round() as u32;
                let height = (snapped.height() * ctx.scale()).round() as u32;
                if width == 0 || height == 0 {
                    return;
                }
                if let Some(mask) = mask(*sprite, width, height) {
                    ctx.draw_mask(snapped, mask, color);
                }
            }
        }
    }
}

thread_local! {
    static MASKS: RefCell<HashMap<(Sprite, u32, u32), Option<ImageSource>>> =
        RefCell::new(HashMap::new());
}

fn mask(sprite: Sprite, width: u32, height: u32) -> Option<ImageSource> {
    let key = (sprite, width, height);
    MASKS.with_borrow_mut(|masks| {
        if masks.len() >= KEPT_SPRITES && !masks.contains_key(&key) {
            masks.clear();
        }
        masks
            .entry(key)
            .or_insert_with(|| raster(sprite, width, height))
            .clone()
    })
}

fn raster(sprite: Sprite, width: u32, height: u32) -> Option<ImageSource> {
    match sprite.draw(width, height) {
        Ok(coverage) => {
            let pixels: Arc<[u8]> = coverage
                .alpha()
                .iter()
                .flat_map(|alpha| [u8::MAX, u8::MAX, u8::MAX, *alpha])
                .collect();
            Some(ImageSource::Rgba {
                width,
                height,
                pixels,
            })
        }
        Err(error) => {
            tracing::warn!(
                "failed to draw terminal sprite {sprite:?} at {width}x{height}: {error}"
            );
            None
        }
    }
}
