use std::time::{Duration, Instant};

use rikka_format::format_duration;

use crate::prelude::*;

const SHOWN_FROM: u64 = 2;

#[derive(Widget)]
pub(crate) struct Elapsed {
    since: Instant,
    #[style]
    style: Style,
}

pub(crate) fn elapsed(since: Instant) -> Elapsed {
    Elapsed {
        since,
        style: Style::default(),
    }
}

impl Widget for Elapsed {
    type State = u64;

    fn layout(&self) -> Layout {
        Layout::row().with(&self.style)
    }

    fn build(&self, seconds: &mut u64) -> Vec<Element> {
        if *seconds < SHOWN_FROM {
            return Vec::new();
        }
        vec![
            text(format_duration(Duration::from_secs(*seconds)))
                .caption()
                .muted()
                .tabular()
                .no_wrap()
                .odometer(Counting::Up)
                .build(),
        ]
    }

    fn paint(&self, seconds: &mut u64, ctx: &mut PaintCtx<'_>) {
        let passed = ctx.now().saturating_duration_since(self.since).as_secs();
        if passed != *seconds {
            *seconds = passed;
            ctx.request_build();
        }
        ctx.wake_at(self.since + Duration::from_secs(passed + 1));
    }
}
