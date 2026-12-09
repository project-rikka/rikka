use animator_sound::{SoundEdit, TrackId};
use rikka_app::prelude::*;
use rikka_ui::motion;

use crate::board::{Reorder, SoundBoard};
use crate::editing::Reach;

const DOT: f32 = 1.4;
const GAP: f32 = 4.5;
const ROWS: usize = 3;

pub(crate) struct Handle {
    track: TrackId,
    index: usize,
    count: usize,
    board: SoundBoard,
    reach: Reach,
}

#[derive(Debug, Default)]
pub(crate) struct HandleState {
    from: Option<f32>,
}

impl Handle {
    pub(crate) fn new(
        track: TrackId,
        index: usize,
        count: usize,
        board: &SoundBoard,
        reach: Reach,
    ) -> Self {
        Self {
            track,
            index,
            count,
            board: board.clone(),
            reach,
        }
    }
}

impl Widget for Handle {
    type State = HandleState;

    fn paint(&self, state: &mut HandleState, ctx: &mut PaintCtx<'_>) {
        let palette = palette();
        let bounds = ctx.bounds();
        let centre = bounds.center();
        let tint = ctx.animate_curve(
            "tint",
            match state.from.is_some() || ctx.hovered() {
                true => palette.text,
                false => palette.text_muted,
            },
            motion::HOVER,
        );
        for row in 0..ROWS {
            for column in [-0.5_f32, 0.5] {
                let y = centre.y + (row as f32 - (ROWS as f32 - 1.0) / 2.0) * GAP;
                ctx.draw_circle(Point::new(centre.x + column * GAP, y), DOT, tint);
            }
        }
    }

    fn event(&self, state: &mut HandleState, event: &Event, ctx: &mut EventCtx<'_>) {
        match *event {
            Event::PointerPressed {
                position,
                button: PointerButton::Primary,
                ..
            } if self.count > 1 => {
                state.from = Some(position.y);
                ctx.capture_pointer();
                ctx.keep_focus();
                ctx.request_paint();
                ctx.call(
                    &self
                        .reach
                        .act_with(|editing, track: TrackId| editing.choose_track(track)),
                    (self.track,),
                );
            }
            Event::PointerMoved(position) => {
                if let Some(from) = state.from {
                    self.board.set_reorder(Some(Reorder {
                        track: self.track,
                        by: position.y - from,
                    }));
                }
            }
            Event::PointerReleased { .. } => {
                if state.from.take().is_none() {
                    return;
                }
                ctx.release_pointer();
                ctx.request_paint();
                let landed = self
                    .board
                    .reorder()
                    .map(|reorder| reorder.index(self.index, self.count));
                let track = self.track;
                ctx.call(
                    &self.reach.act_with(move |editing, landed: Option<usize>| {
                        editing.sound_board().set_reorder(None);
                        if let Some(index) = landed {
                            editing.edit_sound(SoundEdit::MoveTrack { track, index });
                        }
                    }),
                    (landed,),
                );
            }
            Event::PointerCancelled => {
                state.from = None;
                self.board.set_reorder(None);
            }
            _ => {}
        }
    }

    fn cursor(&self, state: &HandleState, _bounds: Rect, _point: Point) -> Option<CursorShape> {
        match state.from {
            Some(_) => Some(CursorShape::Grabbing),
            None if self.count > 1 => Some(CursorShape::Grab),
            None => None,
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.track == other.track
            && self.index == other.index
            && self.count == other.count
            && self.board == other.board
    }

    fn behavior(&self, _state: &HandleState) -> Behavior {
        Behavior::TRACKS_HOVER
    }

    fn debug_name(&self) -> &'static str {
        "SoundTrackHandle"
    }
}

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Handle")
            .field("track", &self.track)
            .finish_non_exhaustive()
    }
}
