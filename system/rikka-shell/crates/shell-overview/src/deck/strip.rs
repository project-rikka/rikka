use rikka_session::gestures::Axis;
use rikka_ui::{Curve, PaintCtx, Spring, is_exiting, motion};
use shell_wallpaper::stage::{ARRIVING, DEPARTING, lerp};

use super::{Aim, Anchor, Deck, DeckState, Membership};
use crate::swipe::{OPENING, PASSING, SwipeState};

const SPREAD: &str = "spread";

const STRIP: &str = "strip";

const WEIGHT: &str = "weight";

pub(super) const SETTLE: Curve = Curve::Spring(Spring::new(1.0, 420.0));

const OVERRUN: f32 = 0.25;

pub(super) struct Slots {
    weights: Vec<f32>,
    centers: Vec<f32>,
    total: f32,
    first_listed: f32,
    last_listed: f32,
}

impl Slots {
    pub(super) fn weight(&self, index: usize) -> f32 {
        self.weights.get(index).copied().unwrap_or(0.0)
    }

    pub(super) fn at(&self, index: usize) -> f32 {
        self.centers.get(index).copied().unwrap_or(0.0)
    }

    pub(super) fn total(&self) -> f32 {
        self.total
    }

    fn track(&self, at: f32) -> f32 {
        at.clamp(self.first_listed - OVERRUN, self.last_listed + OVERRUN)
    }

    fn nearest(&self, at: f32) -> Option<usize> {
        self.centers
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (*a - at).abs().total_cmp(&(*b - at).abs()))
            .map(|(index, _)| index)
    }
}

impl Deck {
    pub(super) fn slots(&self, state: &DeckState, ctx: &mut PaintCtx<'_>) -> Slots {
        let spaces = &self.board.spaces;
        let weights: Vec<f32> = spaces
            .iter()
            .map(|space| {
                let key = (WEIGHT, space.number);
                let listed = space.membership == Membership::Listed;
                match state.born {
                    true => ctx.progress(key, listed, motion::GLIDE, motion::GLIDE),
                    false => ctx.presence(key, listed, motion::GLIDE, motion::GLIDE),
                }
            })
            .collect();
        let drawn = spaces
            .iter()
            .zip(&weights)
            .filter(|(space, weight)| space.membership == Membership::Listed || **weight > 0.0)
            .map(|(space, _)| space.number);
        self.board.drawn.redraw(drawn);
        let mut centers = Vec::with_capacity(weights.len());
        let mut total = 0.0;
        for weight in &weights {
            centers.push(total + (weight - 1.0) / 2.0);
            total += weight;
        }
        let mut listed = spaces
            .iter()
            .zip(&centers)
            .filter(|(space, _)| space.membership == Membership::Listed)
            .map(|(_, center)| *center);
        let first_listed = listed.next().unwrap_or(0.0);
        let last_listed = listed.next_back().unwrap_or(first_listed);
        Slots {
            weights,
            centers,
            total,
            first_listed,
            last_listed,
        }
    }

    pub(super) fn init_scroll(&self, state: &mut DeckState, swiped: &SwipeState) {
        if std::mem::replace(&mut state.born, true) {
            return;
        }
        if let SwipeState::Released(track) = swiped {
            state.thrown = Some(track.id);
            state.passed = Some(track.id);
        }
    }

    pub(super) fn spread(
        &self,
        state: &mut DeckState,
        swiped: &SwipeState,
        ctx: &mut PaintCtx<'_>,
    ) -> f32 {
        match swiped {
            SwipeState::Tracking(track) if track.axis == Axis::Vertical => {
                let spread = track.spread();
                ctx.jump(SPREAD, spread);
                state.flung = false;
                return spread;
            }
            SwipeState::Released(track)
                if track.axis == Axis::Vertical && state.thrown != Some(track.id) =>
            {
                state.thrown = Some(track.id);
                match track.stays_open() {
                    true => {
                        ctx.fling(SPREAD, track.spread(), track.speed / OPENING);
                        state.flung = true;
                    }
                    false => {
                        ctx.jump(SPREAD, track.spread());
                        state.closing = Some(track.id);
                    }
                }
            }
            _ => {}
        }
        if let SwipeState::Released(track) = swiped
            && state.closing == Some(track.id)
            && !is_exiting()
        {
            return track.spread();
        }
        let entering = match state.flung {
            true => SETTLE,
            false => ARRIVING,
        };
        ctx.progress(SPREAD, !is_exiting(), entering, DEPARTING)
            .clamp(0.0, 1.0)
    }

    pub(super) fn focus(
        &self,
        state: &mut DeckState,
        slots: &Slots,
        swiped: &SwipeState,
        spread: f32,
        pitch: f32,
        ctx: &mut PaintCtx<'_>,
    ) -> f32 {
        let output = &self.board.output;
        self.reanchor(state, slots, ctx);

        if let SwipeState::Released(track) = swiped
            && track.sideways_on(output)
            && state.passed != Some(track.id)
        {
            state.passed = Some(track.id);
            let start = started(state, track.id);
            state.aim = self.stepped(track.step()).map(|number| Aim {
                number,
                from: self.showing_number(),
            });
            ctx.fling(
                STRIP,
                slots.track(start + track.passed()),
                track.speed / PASSING,
            );
        }
        let followed = match swiped {
            SwipeState::Tracking(track) if track.sideways_on(output) => {
                Some(slots.track(started(state, track.id) + track.passed()))
            }
            _ => state
                .scrolling
                .as_ref()
                .map(|scrolling| slots.track(scrolling.start + scrolling.travel / pitch.max(1.0))),
        };
        let (at, shown) = match followed {
            Some(at) => {
                ctx.jump(STRIP, at);
                (at, at)
            }
            None => {
                let target = slots.at(self.target(state));
                let at = ctx.animate_curve(STRIP, target, SETTLE);
                (at, lerp(target, at, spread))
            }
        };
        state.focus = at;
        state.anchor = slots.nearest(at).map(|index| Anchor {
            number: self.board.spaces[index].number,
            at: slots.at(index),
        });
        shown
    }

    fn target(&self, state: &mut DeckState) -> usize {
        let showing = self.showing_number();
        if state.aim.is_some_and(|aim| aim.from != showing) {
            state.aim = None;
        }
        state
            .aim
            .and_then(|aim| self.index_of(aim.number))
            .unwrap_or(self.board.showing)
    }

    fn reanchor(&self, state: &mut DeckState, slots: &Slots, ctx: &mut PaintCtx<'_>) {
        let Some(anchor) = state.anchor else {
            return;
        };
        let Some(index) = self
            .board
            .spaces
            .iter()
            .position(|space| space.number == anchor.number)
        else {
            return;
        };
        let by = slots.at(index) - anchor.at;
        if by == 0.0 {
            return;
        }
        ctx.shift(STRIP, by);
        state.focus += by;
        if let Some((_, start)) = &mut state.followed {
            *start += by;
        }
        if let Some(scrolling) = &mut state.scrolling {
            scrolling.start += by;
        }
    }
}

fn started(state: &mut DeckState, id: u64) -> f32 {
    match state.followed {
        Some((followed, start)) if followed == id => start,
        _ => {
            state.followed = Some((id, state.focus));
            state.focus
        }
    }
}
