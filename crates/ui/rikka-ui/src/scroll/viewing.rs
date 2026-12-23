use rikka_types::Rect;

use crate::input::{Event, EventCtx, ScrollSource};
use crate::paint::PaintCtx;
use crate::scroll::bar::{self, Grabbed, Grip, Scroll};
use crate::scroll::place::{Place, ScrollPosition};
use crate::scroll::reveal::Reveal;
use crate::style::Axis;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Following {
    Pinned,
    Gliding,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Held {
    #[default]
    AtEnd,
    Homing,
    ByReader,
}

#[derive(Debug, Default)]
pub struct Viewing {
    pub scroll: Scroll,
    pub grip: Grip,
    held: Held,
    swallows_reveal: bool,
}

impl Viewing {
    pub fn adopt(&mut self, place: Option<&Place>, subject: Option<u64>) -> Option<ScrollPosition> {
        let stand = self.scroll.adopt(place, subject)?;
        self.held = match stand.ended {
            true => Held::AtEnd,
            false => Held::ByReader,
        };
        Some(stand)
    }

    pub fn opened(&mut self) {
        self.scroll.snap(0.0);
        self.held = Held::AtEnd;
    }

    pub fn holds_end(&self) -> bool {
        self.held == Held::AtEnd
    }

    pub fn settle(&mut self, furthest: f32) {
        if !bar::at_end(self.scroll.target(), furthest) {
            self.held = Held::ByReader;
        }
    }

    pub fn heed(&mut self, place: Option<&Place>, furthest: f32, room: f32) {
        if self.scroll.heed(place, furthest, room) {
            self.held = Held::Homing;
        }
    }

    pub fn follow(&mut self, furthest: f32, room: f32, following: Following) {
        if furthest <= 0.0 {
            self.held = Held::AtEnd;
        }
        if self.held == Held::Homing && bar::at_end(self.scroll.rendered(), furthest) {
            self.held = Held::AtEnd;
        }
        if self.glides(following) {
            self.scroll.leap_within(furthest, room);
        }
        self.seek_end(furthest, following);
    }

    /// Heads for an end whose place is only estimated yet. Unlike [`follow`](Viewing::follow) it
    /// never decides whether the end is still followed, and a glide keeps its distance.
    pub fn seek_end(&mut self, furthest: f32, following: Following) {
        if self.glides(following) {
            self.scroll.aim(furthest);
        } else if self.holds_end() {
            self.scroll.snap(furthest);
        }
    }

    fn glides(&self, following: Following) -> bool {
        match self.held {
            Held::ByReader => false,
            Held::Homing => true,
            Held::AtEnd => following == Following::Gliding,
        }
    }

    pub fn swallows_next_reveal(&mut self, swallows: bool) {
        self.swallows_reveal = swallows;
    }

    pub fn reveal(
        &mut self,
        axis: Axis,
        room: Rect,
        rect: Rect,
        furthest: f32,
        reveal: Reveal,
    ) -> bool {
        if furthest <= 0.0 {
            return false;
        }
        let start = axis.coord(rect.origin) - axis.coord(room.origin) + self.scroll.rendered();
        match reveal {
            Reveal::Nearest if self.swallows_reveal => {}
            Reveal::Nearest => self.aim_at(start, axis.room(rect), axis.room(room), furthest),
            Reveal::Start => self.steer_to(start.clamp(0.0, furthest), furthest),
        }
        true
    }

    pub fn aim_at(&mut self, start: f32, height: f32, room: f32, furthest: f32) {
        let from = self.scroll.target().clamp(0.0, furthest);
        self.steer_to(bar::follow(from, start, height, room, furthest), furthest);
    }

    fn steer_to(&mut self, target: f32, furthest: f32) {
        let from = self.scroll.target().clamp(0.0, furthest);
        self.scroll.aim(target);
        self.steered(from, furthest);
    }

    pub fn grabbed(
        &mut self,
        axis: Axis,
        track: Rect,
        content: f32,
        furthest: f32,
        event: &Event,
        ctx: &mut EventCtx<'_>,
    ) -> bool {
        let took = self
            .grip
            .handle_event(axis, track, content, self.scroll.rendered(), event, ctx);
        match took {
            Grabbed::Missed => false,
            Grabbed::Moved(to) => {
                let from = self.scroll.target().clamp(0.0, furthest);
                self.scroll.snap(to);
                self.steered(from, furthest);
                true
            }
            Grabbed::Rested => true,
        }
    }

    pub fn nudged(&mut self, delta: f32, furthest: f32) -> bool {
        if delta != 0.0 {
            self.scroll.interrupt();
        }
        let from = self.scroll.target().clamp(0.0, furthest);
        let moved = self.scroll.nudge(delta, furthest);
        self.steered_by(moved, from, delta, furthest);
        moved
    }

    pub fn scrolled(&mut self, delta: f32, source: ScrollSource, furthest: f32) -> bool {
        self.scroll.seize(delta, source);
        let from = self.scroll.target().clamp(0.0, furthest);
        let took = self.scroll.scrolled(delta, source, furthest);
        let moved = self.scroll.target().clamp(0.0, furthest) != from;
        self.steered_by(moved, from, delta, furthest);
        took
    }

    pub fn halts_on(&mut self, event: &Event) -> bool {
        self.scroll.halts_on(event)
    }

    pub fn is_coasting(&self) -> bool {
        self.scroll.is_coasting()
    }

    pub fn advance(&mut self, ctx: &mut PaintCtx<'_>, axis: Axis, furthest: f32) -> f32 {
        let lifted = self.scroll.is_lifted();
        let from = self.scroll.target().clamp(0.0, furthest);
        let offset = self.scroll.advance(ctx, axis, furthest);
        if lifted && self.scroll.is_coasting() {
            self.steered(from, furthest);
        }
        offset
    }

    fn steered_by(&mut self, moved: bool, from: f32, delta: f32, furthest: f32) {
        if moved {
            self.steered(from, furthest);
        } else if delta > 0.0 && self.held == Held::ByReader && bar::at_end(from, furthest) {
            self.rejoin(furthest);
        }
    }

    fn steered(&mut self, from: f32, furthest: f32) {
        let to = self.scroll.target();
        if to < from {
            self.held = Held::ByReader;
        } else if to > from && bar::at_end(to, furthest) {
            self.rejoin(furthest);
        }
    }

    fn rejoin(&mut self, furthest: f32) {
        self.held = match bar::at_end(self.scroll.rendered(), furthest) {
            true => Held::AtEnd,
            false => Held::Homing,
        };
    }

    pub fn paint_bar(
        &mut self,
        ctx: &mut PaintCtx<'_>,
        axis: Axis,
        track: Rect,
        content: f32,
        offset: f32,
    ) {
        let dragging = self.grip.is_dragging();
        let hovered = ctx.hovered();
        bar::paint_thumb(ctx, axis, track, content, offset, (hovered, dragging));
    }
}
