use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use animator_sound::{Arrangement, ClipId, TrackId};
use rikka_app::prelude::TextDocument;
use rikka_ui::{Observed, Observers};

use crate::geometry::TRACK_HEIGHT;

#[derive(Clone, Debug, Default)]
pub struct SoundBoard(Rc<Inner>);

#[derive(Debug, Default)]
struct Inner {
    state: RefCell<State>,
    observers: Observers,
}

#[derive(Debug)]
struct State {
    picked: BTreeSet<ClipId>,
    snapping: bool,
    top: f32,
    room: f32,
    reorder: Option<Reorder>,
    renaming: Option<(TrackId, TextDocument)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            picked: BTreeSet::new(),
            snapping: true,
            top: 0.0,
            room: 0.0,
            reorder: None,
            renaming: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reorder {
    pub track: TrackId,
    pub by: f32,
}

impl Reorder {
    #[must_use]
    pub fn index(&self, from: usize, count: usize) -> usize {
        let moved = (from as f32 + self.by / TRACK_HEIGHT).round();
        (moved.max(0.0) as usize).min(count.saturating_sub(1))
    }

    #[must_use]
    pub fn offset(&self, order: &[TrackId], index: usize) -> f32 {
        let Some(from) = order.iter().position(|id| *id == self.track) else {
            return 0.0;
        };
        if from == index {
            return self.by;
        }
        let to = self.index(from, order.len());
        if from < index && index <= to {
            -TRACK_HEIGHT
        } else if to <= index && index < from {
            TRACK_HEIGHT
        } else {
            0.0
        }
    }
}

impl SoundBoard {
    fn changed(&self) {
        self.0.observers.changed();
    }

    #[must_use]
    pub fn picked(&self) -> BTreeSet<ClipId> {
        self.0.observers.read();
        self.0.state.borrow().picked.clone()
    }

    #[must_use]
    pub fn picked_in(&self, arrangement: &Arrangement) -> Vec<ClipId> {
        self.picked()
            .into_iter()
            .filter(|clip| arrangement.clip(*clip).is_some())
            .collect()
    }

    pub fn pick(&self, picked: BTreeSet<ClipId>) {
        let mut state = self.0.state.borrow_mut();
        if state.picked == picked {
            return;
        }
        state.picked = picked;
        drop(state);
        self.changed();
    }

    #[must_use]
    pub fn snaps(&self) -> bool {
        self.0.observers.read();
        self.0.state.borrow().snapping
    }

    pub fn toggle_snapping(&self) {
        let mut state = self.0.state.borrow_mut();
        state.snapping = !state.snapping;
        drop(state);
        self.changed();
    }

    #[must_use]
    pub fn top(&self) -> f32 {
        self.0.observers.read();
        self.0.state.borrow().top
    }

    pub fn measured(&self, room: f32, tracks: usize) {
        let mut state = self.0.state.borrow_mut();
        state.room = room;
        let top = clamped(state.top, room, tracks);
        if top == state.top {
            return;
        }
        state.top = top;
        drop(state);
        self.changed();
    }

    #[must_use]
    pub fn room(&self) -> f32 {
        self.0.state.borrow().room
    }

    pub fn scroll_to(&self, top: f32, tracks: usize) {
        let mut state = self.0.state.borrow_mut();
        let top = clamped(top, state.room, tracks);
        if top == state.top {
            return;
        }
        state.top = top;
        drop(state);
        self.changed();
    }

    #[must_use]
    pub fn reorder(&self) -> Option<Reorder> {
        self.0.observers.read();
        self.0.state.borrow().reorder
    }

    pub fn set_reorder(&self, reorder: Option<Reorder>) {
        let mut state = self.0.state.borrow_mut();
        if state.reorder == reorder {
            return;
        }
        state.reorder = reorder;
        drop(state);
        self.changed();
    }

    #[must_use]
    pub fn renaming(&self) -> Option<(TrackId, TextDocument)> {
        self.0.observers.read();
        self.0.state.borrow().renaming.clone()
    }

    pub fn start_renaming(&self, track: TrackId, name: &str) {
        let document = TextDocument::new(name);
        document.select_all();
        self.0.state.borrow_mut().renaming = Some((track, document));
        self.changed();
    }

    pub fn finish_renaming(&self) -> Option<(TrackId, String)> {
        let (track, document) = self.0.state.borrow_mut().renaming.take()?;
        self.changed();
        Some((track, document.text()))
    }
}

fn clamped(top: f32, room: f32, tracks: usize) -> f32 {
    let content = tracks as f32 * TRACK_HEIGHT;
    top.clamp(0.0, (content - room).max(0.0))
}

impl PartialEq for SoundBoard {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Observed for SoundBoard {
    fn observers(&self) -> &Observers {
        &self.0.observers
    }
}
