use std::time::{Duration, Instant};

use rikka_format::format_duration;
use rikka_types::{Key, Point, PointerButton, Rect};
use rikka_ui::text::TextRun;
use rikka_ui::{
    Action, Behavior, Event, EventCtx, IntoHandler, Layout, Length, PaintCtx, Quad, Style, Widget,
    measure_text, motion,
};

const HEIGHT: f32 = 24.0;
const TRACK: f32 = 4.0;
const SWELL: f32 = 1.5;
const KNOB: f32 = 12.0;
const LABEL: f32 = 46.0;
const LABEL_GAP: f32 = 8.0;
const LABEL_TEXT: f32 = 11.5;
const ARROW_STEP: Duration = Duration::from_secs(5);
const PAGE_SHARE: f64 = 0.1;
const PIXEL_STEP: f64 = 0.5;
const SOONEST_WAKE: Duration = Duration::from_millis(16);
const LATEST_WAKE: Duration = Duration::from_millis(500);
const CAUGHT_UP: Duration = Duration::from_millis(500);
const SEEK_PATIENCE: Duration = Duration::from_secs(2);

#[must_use]
#[derive(Widget)]
pub struct SeekBar {
    #[debug]
    position: Duration,
    #[debug]
    length: Duration,
    since: Option<Instant>,
    times: bool,
    enabled: bool,
    on_seek: Action<(Duration,)>,
    on_scrub: Action<(Duration,)>,
    #[style]
    style: Style,
}

pub fn seek_bar(position: Duration, length: Duration) -> SeekBar {
    SeekBar {
        position,
        length,
        since: None,
        times: false,
        enabled: true,
        on_seek: Action::default(),
        on_scrub: Action::default(),
        style: Style::default(),
    }
}

impl SeekBar {
    pub fn running_since(mut self, since: impl Into<Option<Instant>>) -> Self {
        self.since = since.into();
        self
    }

    pub fn times(mut self) -> Self {
        self.times = true;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn on_seek<Marker>(mut self, on_seek: impl IntoHandler<(Duration,), (), Marker>) -> Self {
        self.on_seek = Action::new(on_seek);
        self
    }

    pub fn on_scrub<Marker>(mut self, on_scrub: impl IntoHandler<(Duration,), (), Marker>) -> Self {
        self.on_scrub = Action::new(on_scrub);
        self
    }

    fn is_active(&self) -> bool {
        self.enabled && !self.length.is_zero() && self.on_seek.is_set()
    }

    fn live(&self, now: Instant) -> Duration {
        let ran = self
            .since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        (self.position + ran).min(self.length)
    }

    fn lane(&self, bounds: Rect) -> Rect {
        let label = match self.times {
            true => LABEL,
            false => KNOB / 2.0,
        };
        Rect::new(
            bounds.x() + label,
            bounds.y(),
            (bounds.width() - label * 2.0).max(0.0),
            bounds.height(),
        )
    }

    fn at(&self, bounds: Rect, x: f32) -> Duration {
        let lane = self.lane(bounds);
        if lane.width() <= 0.0 {
            return Duration::ZERO;
        }
        let along = ((x - lane.x()) / lane.width()).clamp(0.0, 1.0);
        self.length.mul_f32(along)
    }

    fn fraction(&self, at: Duration) -> f32 {
        match self.length.is_zero() {
            true => 0.0,
            false => (at.as_secs_f64() / self.length.as_secs_f64()).clamp(0.0, 1.0) as f32,
        }
    }

    fn wake(&self, lane: Rect, now: Instant) -> Option<Instant> {
        self.since?;
        if self.length.is_zero() {
            return None;
        }
        let per_second = f64::from(lane.width()) / self.length.as_secs_f64();
        let moved = match per_second > 0.0 {
            true => Duration::from_secs_f64(PIXEL_STEP / per_second),
            false => LATEST_WAKE,
        };
        let tick = match self.times {
            true => {
                Duration::from_secs(1)
                    - Duration::from_nanos(u64::from(self.live(now).subsec_nanos()))
            }
            false => LATEST_WAKE,
        };
        Some(now + moved.min(tick).clamp(SOONEST_WAKE, LATEST_WAKE))
    }

    fn seek(&self, state: &mut SeekBarState, to: Duration, ctx: &mut EventCtx<'_>) {
        state.sought = Some(Sought { to, until: None });
        ctx.act(&self.on_seek, (to,));
        ctx.request_paint();
        ctx.set_handled();
    }

    fn keyed(&self, state: &mut SeekBarState, key: Key, ctx: &mut EventCtx<'_>) {
        let from = state.shown(self.live(Instant::now()), Instant::now());
        let page = self.length.mul_f64(PAGE_SHARE);
        let to = match key {
            Key::ArrowLeft | Key::ArrowDown => from.saturating_sub(ARROW_STEP),
            Key::ArrowRight | Key::ArrowUp => from + ARROW_STEP,
            Key::PageDown => from.saturating_sub(page),
            Key::PageUp => from + page,
            Key::Home => Duration::ZERO,
            Key::End => self.length,
            _ => return,
        };
        self.seek(state, to.min(self.length), ctx);
    }

    fn paint_times(&self, ctx: &mut PaintCtx<'_>, shown: Duration) {
        let bounds = ctx.bounds();
        let muted = ctx.theme().dim(ctx.palette().text_muted, !self.enabled);
        let elapsed = TextRun::new(format_duration(shown), LABEL_TEXT).no_wrap();
        let total = TextRun::new(format_duration(self.length), LABEL_TEXT).no_wrap();
        let line = measure_text(&elapsed, None).height;
        let y = bounds.center().y - line / 2.0;
        ctx.draw_text(
            Rect::new(bounds.x(), y, LABEL - LABEL_GAP, line),
            elapsed,
            muted,
        );
        let width = measure_text(&total, None).width;
        ctx.draw_text(
            Rect::new(bounds.max_x() - width, y, width, line),
            total,
            muted,
        );
    }
}

#[derive(Debug)]
struct Sought {
    to: Duration,
    until: Option<Instant>,
}

#[derive(Debug, Default)]
#[doc(hidden)]
pub struct SeekBarState {
    dragging: Option<Duration>,
    sought: Option<Sought>,
}

impl SeekBarState {
    fn shown(&mut self, live: Duration, now: Instant) -> Duration {
        if let Some(sought) = &mut self.sought {
            let until = *sought.until.get_or_insert(now + SEEK_PATIENCE);
            let caught = live.abs_diff(sought.to) < CAUGHT_UP;
            if caught || now >= until {
                self.sought = None;
            }
        }
        self.dragging
            .or(self.sought.as_ref().map(|sought| sought.to))
            .unwrap_or(live)
    }
}

impl Widget for SeekBar {
    type State = SeekBarState;

    fn layout(&self) -> Layout {
        Layout::row()
            .size(Length::FILL, Length::px(HEIGHT))
            .fixed()
            .with(&self.style)
    }

    fn paint(&self, state: &mut SeekBarState, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        let now = ctx.now();
        let palette = ctx.palette();
        let lane = self.lane(bounds);
        let shown = state.shown(self.live(now), now);
        let engaged =
            self.is_active() && (ctx.hovered() || ctx.focused() || state.dragging.is_some());

        let swell = ctx.animate_curve("swell", if engaged { SWELL } else { 1.0 }, motion::MORPH);
        let thickness = TRACK * swell;
        let track = Rect::new(
            lane.x(),
            lane.center().y - thickness / 2.0,
            lane.width(),
            thickness,
        );
        ctx.draw_quad(
            Quad::new(track)
                .fill(palette.surface_variant)
                .radius(thickness / 2.0),
        );
        let fill = ctx.theme().dim(palette.accent, !self.enabled);
        let filled = Rect::new(
            track.x(),
            track.y(),
            track.width() * self.fraction(shown),
            thickness,
        );
        ctx.draw_quad(Quad::new(filled).fill(fill).radius(thickness / 2.0));

        let knob = ctx.animate_curve("knob", if engaged { KNOB } else { 0.0 }, motion::MORPH);
        if knob > 0.5 {
            let center = Point::new(filled.max_x(), track.center().y);
            ctx.draw_quad(
                Quad::new(Rect::from_circle(center, knob / 2.0))
                    .fill(palette.on_accent)
                    .stroke(1.0, palette.outline)
                    .radius(knob / 2.0),
            );
        }

        if self.times {
            self.paint_times(ctx, shown);
        }

        if state.sought.is_some() {
            ctx.request_frame();
        } else if state.dragging.is_none()
            && let Some(at) = self.wake(lane, now)
        {
            ctx.wake_at(at);
        }
    }

    fn event(&self, state: &mut SeekBarState, event: &Event, ctx: &mut EventCtx<'_>) {
        if !self.is_active() {
            return;
        }
        let bounds = ctx.bounds();
        match *event {
            Event::PointerPressed {
                button: PointerButton::Primary,
                position,
                ..
            } if bounds.contains(position) => {
                let at = self.at(bounds, position.x);
                state.dragging = Some(at);
                ctx.act(&self.on_scrub, (at,));
                ctx.capture_pointer();
                ctx.request_paint();
                ctx.set_handled();
            }
            Event::PointerMoved(position) if state.dragging.is_some() => {
                let at = self.at(bounds, position.x);
                if state.dragging != Some(at) {
                    state.dragging = Some(at);
                    ctx.act(&self.on_scrub, (at,));
                    ctx.request_paint();
                }
                ctx.set_handled();
            }
            Event::PointerReleased {
                button: PointerButton::Primary,
                ..
            } => {
                if let Some(at) = state.dragging.take() {
                    ctx.release_pointer();
                    self.seek(state, at, ctx);
                }
            }
            Event::PointerCancelled if state.dragging.is_some() => {
                state.dragging = None;
                ctx.request_paint();
            }
            Event::KeyPressed { key, .. } if ctx.focused() => self.keyed(state, key, ctx),
            _ => {}
        }
    }

    fn behavior(&self, _state: &SeekBarState) -> Behavior {
        Behavior::TRACKS_HOVER | Behavior::FOCUSABLE.when(self.is_active())
    }

    fn same(&self, other: &Self) -> bool {
        self.position == other.position
            && self.length == other.length
            && self.since == other.since
            && self.times == other.times
            && self.enabled == other.enabled
            && self.on_seek == other.on_seek
            && self.on_scrub == other.on_scrub
            && self.style == other.style
    }
}
