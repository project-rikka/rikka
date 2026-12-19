use std::time::{Duration, Instant};

use rikka_audio_spectrum::{Analyzer, Bands, Channels};
use rikka_sound::{Cursor, Frame, Tap};
use rikka_ui::PaintCtx;

const LISTEN: Duration = Duration::from_millis(120);

#[derive(Debug, Default)]
pub struct Listener {
    cursor: Cursor,
    frames: Vec<Frame>,
    painted: Option<Instant>,
}

#[derive(Debug)]
pub struct Heard<'a> {
    pub frames: &'a [Frame],
    pub elapsed: Duration,
    pub fresh: bool,
}

impl Listener {
    pub fn hear(&mut self, tap: Option<&Tap>, now: Instant) -> Heard<'_> {
        let elapsed = self
            .painted
            .replace(now)
            .map_or(Duration::ZERO, |then| now.saturating_duration_since(then));
        self.frames.clear();
        let fresh = tap.is_some_and(|tap| tap.take(&mut self.cursor, &mut self.frames));
        Heard {
            frames: &self.frames,
            elapsed,
            fresh,
        }
    }

    pub fn pace(ctx: &mut PaintCtx<'_>, tap: Option<&Tap>, moving: bool) {
        if moving {
            ctx.request_frame();
        } else if tap.is_some() {
            let now = ctx.now();
            ctx.wake_at(now + LISTEN);
        }
    }
}

pub fn fitted(
    analyzer: &mut Option<Analyzer>,
    bands: Bands,
    channels: Channels,
    rate: u32,
) -> &mut Analyzer {
    if analyzer
        .as_ref()
        .is_none_or(|analyzer| !analyzer.fits(bands, channels, rate))
    {
        *analyzer = Some(Analyzer::new(bands, channels, rate));
    }
    analyzer.get_or_insert_with(|| Analyzer::new(bands, channels, rate))
}

#[must_use]
pub fn same_tap(mine: Option<&Tap>, theirs: Option<&Tap>) -> bool {
    match (mine, theirs) {
        (Some(mine), Some(theirs)) => mine.is(theirs),
        (None, None) => true,
        _ => false,
    }
}
