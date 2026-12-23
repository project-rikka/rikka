use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use rikka_types::Rect;
use rikka_ui::*;

pub(crate) struct Drawn<K>(RefCell<HashMap<K, Rect>>);

impl<K> Default for Drawn<K> {
    fn default() -> Self {
        Drawn(RefCell::default())
    }
}

impl<K: Copy + Eq + Hash> Drawn<K> {
    pub(crate) fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    pub(crate) fn rects(&self) -> HashMap<K, Rect> {
        self.0.borrow().clone()
    }

    pub(crate) fn top(&self, name: K) -> Option<f32> {
        self.0.borrow().get(&name).map(Rect::y)
    }
}

pub(crate) struct DrawnRow<K> {
    pub(crate) name: K,
    pub(crate) height: f32,
    pub(crate) drawn: Rc<Drawn<K>>,
}

impl<K: Copy + Eq + Hash + 'static> Widget for DrawnRow<K> {
    type State = ();

    fn behavior(&self, _state: &()) -> Behavior {
        Behavior::PAINTS_OFFSCREEN | Behavior::TRACKS_PLACE
    }

    fn layout(&self) -> Layout {
        Layout::row().size(Length::FILL, Length::px(self.height))
    }

    fn event(&self, (): &mut (), event: &Event, ctx: &mut EventCtx<'_>) {
        if let Event::PointerPressed { .. } = event {
            ctx.set_handled();
        }
    }

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        self.drawn.0.borrow_mut().insert(self.name, ctx.bounds());
    }
}
