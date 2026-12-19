use std::time::{Duration, Instant};

use bilibili_danmaku::{Settings, Stage};
use rikka_app::prelude::*;
use rikka_ui::text::TextRun;

use crate::streams::DanmakuSnapshot;

const SHADOW: f32 = 1.0;
const OWN_BORDER: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Moment {
    Video {
        position: Duration,
        at: Instant,
        playing: bool,
    },
    Live {
        origin: Instant,
    },
}

impl Moment {
    fn now(self) -> (Duration, bool) {
        match self {
            Moment::Video {
                position,
                at,
                playing: true,
            } => (position + at.elapsed(), true),
            Moment::Video {
                position,
                playing: false,
                ..
            } => (position, false),
            Moment::Live { origin } => (origin.elapsed(), true),
        }
    }
}

#[must_use]
#[derive(Widget)]
pub(crate) struct DanmakuLayer {
    #[debug]
    snapshot: DanmakuSnapshot,
    moment: Moment,
    settings: Settings,
    opacity: f32,
    #[style]
    style: Style,
}

pub(crate) fn danmaku_layer(
    snapshot: DanmakuSnapshot,
    moment: Moment,
    settings: Settings,
    opacity: f32,
) -> DanmakuLayer {
    DanmakuLayer {
        snapshot,
        moment,
        settings,
        opacity,
        style: Style::default(),
    }
}

#[derive(Debug, Default)]
#[doc(hidden)]
pub(crate) struct DanmakuState {
    stage: Stage,
    source: u64,
    version: u64,
}

impl Widget for DanmakuLayer {
    type State = DanmakuState;

    fn layout(&self) -> Layout {
        Layout::row()
            .size(Length::FILL, Length::FILL)
            .with(&self.style)
    }

    fn hit_test(&self, _: Rect, _: Point) -> bool {
        false
    }

    fn paint(&self, state: &mut DanmakuState, ctx: &mut PaintCtx<'_>) {
        let snapshot = &self.snapshot;
        if state.source != snapshot.source {
            state.stage.clear();
            state.source = snapshot.source;
            state.version = 0;
        }
        if state.version != snapshot.version {
            state.stage.extend(snapshot.items.iter().cloned());
            state.version = snapshot.version;
        }
        let bounds = ctx.bounds();
        let (now, running) = self.moment.now();
        let mut measure = |text: &str, size: f32| {
            measure_text(&TextRun::new(text.to_owned(), size).no_wrap(), None).width
        };
        let placed = state.stage.frame(
            now,
            bounds.width(),
            bounds.height(),
            &self.settings,
            &mut measure,
        );
        for item in &placed {
            let run = TextRun::new(item.text.to_string(), item.size)
                .no_wrap()
                .medium();
            let line = item.size * 1.25;
            let rect = Rect::new(
                bounds.x() + item.x,
                bounds.y() + item.y,
                item.width + 2.0,
                line,
            );
            let shade = Rect::new(
                rect.x() + SHADOW,
                rect.y() + SHADOW,
                rect.width(),
                rect.height(),
            );
            ctx.draw_text(
                shade,
                run.clone(),
                Color::BLACK.with_alpha(0.75 * self.opacity),
            );
            ctx.draw_text(
                rect,
                run,
                crate::brand::danmaku_color(item.color).with_alpha(self.opacity),
            );
            if item.own {
                ctx.draw_quad(
                    Quad::new(Rect::new(
                        rect.x() - 4.0,
                        rect.y(),
                        rect.width() + 8.0,
                        rect.height(),
                    ))
                    .stroke(OWN_BORDER, Color::WHITE.with_alpha(self.opacity))
                    .radius(4.0),
                );
            }
        }
        if let Moment::Live { .. } = self.moment {
            state.stage.forget_before(now);
        }
        if running {
            ctx.request_frame();
        }
    }
}
