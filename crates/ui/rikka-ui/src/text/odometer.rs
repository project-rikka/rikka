use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rikka_animation::{Channel, Presence};
use rikka_types::Point;

use crate::motion::{GLIDE, ROLL_IN, ROLL_OUT};
use crate::paint::{Ink, PaintCtx};
use crate::text::{TextLayout, TextRun};
use crate::view::hash_of;

const TRAVEL_PER_EM: f32 = 0.4;

const BELOW: f32 = 1.0;

const ABOVE: f32 = -1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Counting {
    Value(f64),
    Up,
}

#[derive(Debug, Default)]
pub struct Odometer {
    reading: Option<Reading>,
    value: Option<f64>,
    origin: Point,
    glyphs: Vec<Glyph>,
    moving_since: Option<Instant>,
}

impl Odometer {
    pub(crate) fn show(
        &mut self,
        ctx: &mut PaintCtx<'_>,
        run: TextRun,
        laid: Arc<TextLayout>,
        counting: Counting,
    ) {
        let now = ctx.now();
        let origin = ctx.bounds().origin;
        let elapsed = self
            .moving_since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        for glyph in &mut self.glyphs {
            glyph.advance(elapsed);
        }
        self.glyphs.retain(|glyph| !glyph.has_left());
        let reading = Reading { run, laid };
        let rises = match counting {
            Counting::Up => true,
            Counting::Value(value) => {
                let rises = self.value.is_none_or(|before| value >= before);
                self.value = Some(value);
                rises
            }
        };
        match self.reading.take() {
            Some(_) if reading.laid.is_elided() => self.glyphs.clear(),
            Some(shown) if shown.run.content != reading.run.content => {
                self.change(&shown, &reading, rises, self.origin.x - origin.x);
            }
            _ => self.relay(&reading),
        }
        self.reading = Some(reading);
        self.origin = origin;
        if !self.glyphs.iter().any(Glyph::is_moving) {
            self.glyphs.clear();
        }
        let moving = !self.glyphs.is_empty();
        self.moving_since = moving.then_some(now);
        if moving {
            ctx.request_frame();
        }
    }

    pub(crate) fn draw(&self, ctx: &mut PaintCtx<'_>, ink: Ink, offset: Point) {
        let Some(reading) = &self.reading else {
            return;
        };
        let bounds = ctx.bounds().translate(offset);
        if self.glyphs.is_empty() {
            ctx.draw_laid_text(bounds, reading.run.clone(), reading.laid.clone(), ink);
            return;
        }
        let travel = reading.run.size * TRAVEL_PER_EM;
        for glyph in &self.glyphs {
            let shown = glyph.presence.progress();
            if shown <= 0.0 {
                continue;
            }
            let at = bounds.translate(Point::new(glyph.drift.value, glyph.lift.value * travel));
            ctx.with_opacity(shown, |ctx| {
                ctx.draw_text_part(
                    at,
                    glyph.reading.run.clone(),
                    glyph.reading.laid.clone(),
                    glyph.range.clone(),
                    ink,
                );
            });
        }
    }

    fn relay(&mut self, reading: &Reading) {
        if self.glyphs.is_empty() {
            return;
        }
        for piece in pieces(&reading.run.content) {
            if let Some(glyph) = self
                .glyphs
                .iter_mut()
                .find(|glyph| glyph.exit.is_none() && glyph.identity == piece.identity)
            {
                glyph.rebase(reading, piece.range);
            }
        }
    }

    fn change(&mut self, shown: &Reading, reading: &Reading, rises: bool, shift: f32) {
        if self.glyphs.is_empty() {
            self.glyphs = pieces(&shown.run.content)
                .into_iter()
                .map(|piece| Glyph::resting(shown, piece))
                .collect();
        }
        for glyph in &mut self.glyphs {
            glyph.drift.value += shift;
        }
        let before = self.glyphs.len();
        let mut kept = vec![false; before];
        for piece in pieces(&reading.run.content) {
            match self.glyphs[..before]
                .iter()
                .position(|glyph| glyph.identity == piece.identity)
            {
                Some(at) => {
                    kept[at] = true;
                    let glyph = &mut self.glyphs[at];
                    glyph.exit = None;
                    glyph.glide(reading, piece.range);
                }
                None => self.glyphs.push(Glyph::arriving(reading, piece, rises)),
            }
        }
        for (glyph, kept) in self.glyphs.iter_mut().zip(kept) {
            if !kept && glyph.exit.is_none() {
                glyph.exit = Some(if rises { ABOVE } else { BELOW });
            }
        }
        for glyph in &mut self.glyphs {
            glyph.advance(Duration::ZERO);
        }
    }
}

#[derive(Clone, Debug)]
struct Reading {
    run: TextRun,
    laid: Arc<TextLayout>,
}

#[derive(Debug)]
struct Glyph {
    identity: u64,
    reading: Reading,
    range: Range<usize>,
    left: f32,
    drift: Channel,
    lift: Channel,
    presence: Presence,
    exit: Option<f32>,
}

impl Glyph {
    fn resting(reading: &Reading, piece: Piece) -> Glyph {
        Glyph {
            identity: piece.identity,
            reading: reading.clone(),
            left: left_of(&reading.laid, &piece.range),
            range: piece.range,
            drift: Channel::new(0.0),
            lift: Channel::new(0.0),
            presence: Presence::SHOWN,
            exit: None,
        }
    }

    fn arriving(reading: &Reading, piece: Piece, rises: bool) -> Glyph {
        Glyph {
            lift: Channel::new(if rises { BELOW } else { ABOVE }),
            presence: Presence::HIDDEN,
            ..Glyph::resting(reading, piece)
        }
    }

    fn rebase(&mut self, reading: &Reading, range: Range<usize>) {
        self.left = left_of(&reading.laid, &range);
        self.reading = reading.clone();
        self.range = range;
    }

    fn glide(&mut self, reading: &Reading, range: Range<usize>) {
        let left = self.left;
        self.rebase(reading, range);
        self.drift.value += left - self.left;
    }

    fn advance(&mut self, elapsed: Duration) {
        let (curve, lift) = match self.exit {
            None => (ROLL_IN, 0.0),
            Some(exit) => (ROLL_OUT, exit),
        };
        self.presence.advance(self.exit.is_none(), curve, elapsed);
        self.lift.advance(curve, lift, elapsed);
        self.drift.advance(GLIDE, 0.0, elapsed);
    }

    fn has_left(&self) -> bool {
        self.exit.is_some() && self.presence.is_resting()
    }

    fn is_moving(&self) -> bool {
        !self.presence.is_resting() || !self.lift.is_resting() || !self.drift.is_resting()
    }
}

fn left_of(laid: &TextLayout, range: &Range<usize>) -> f32 {
    laid.selection_rects(range.clone())
        .iter()
        .map(|(_, rect)| rect.x())
        .reduce(f32::min)
        .unwrap_or(0.0)
}

#[derive(Hash)]
enum Place<'a> {
    Digit {
        run: usize,
        from_end: usize,
        digit: char,
    },
    Text {
        run: usize,
        text: &'a str,
    },
}

struct Piece {
    identity: u64,
    range: Range<usize>,
}

fn pieces(value: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut start = 0;
    for (run, text) in runs(value).enumerate() {
        if text.starts_with(char::is_numeric) {
            let digits = text.chars().count();
            for (at, (offset, digit)) in text.char_indices().enumerate() {
                let place = Place::Digit {
                    run,
                    from_end: digits - at,
                    digit,
                };
                let from = start + offset;
                pieces.push(Piece {
                    identity: hash_of(place),
                    range: from..from + digit.len_utf8(),
                });
            }
        } else {
            pieces.push(Piece {
                identity: hash_of(Place::Text { run, text }),
                range: start..start + text.len(),
            });
        }
        start += text.len();
    }
    pieces
}

fn runs(value: &str) -> impl Iterator<Item = &str> {
    let mut rest = value;
    std::iter::from_fn(move || {
        let numeric = rest.chars().next()?.is_numeric();
        let end = rest
            .find(|character: char| character.is_numeric() != numeric)
            .unwrap_or(rest.len());
        let (run, after) = rest.split_at(end);
        rest = after;
        Some(run)
    })
}
