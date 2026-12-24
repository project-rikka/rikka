use std::time::{Duration, Instant};

use rikka_renderer::Scene;
use rikka_types::{Key, KeyCode, KeyLocation, Modifiers, Point, PointerButton, ScrollDelta, Size};
use rikka_ui::{Event, Rendering, ScrollSource, State, TypedUi};

pub(crate) struct Shown<S: State> {
    pub(crate) ui: TypedUi<S>,
    scene: Scene,
    clock: Instant,
}

impl<S: State> Shown<S> {
    pub(crate) fn new(mut ui: TypedUi<S>, view: Size) -> Shown<S> {
        ui.set_viewport(view, 1.0);
        Shown {
            ui,
            scene: Scene::new(),
            clock: Instant::now(),
        }
    }

    pub(crate) fn frame(&mut self, by: Duration) {
        self.clock += by;
        self.ui
            .render(Rendering::new(&mut self.scene).with_time(self.clock));
    }

    pub(crate) fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.ui.handle_event(Event::KeyPressed {
            key,
            code: KeyCode::UNKNOWN,
            location: KeyLocation::Standard,
            modifiers,
        });
    }

    pub(crate) fn click(&mut self, at: Point, button: PointerButton, modifiers: Modifiers) {
        self.pointer(at, at, button, modifiers);
    }

    pub(crate) fn drag(&mut self, from: Point, to: Point) {
        self.pointer(from, to, PointerButton::Primary, Modifiers::NONE);
    }

    pub(crate) fn wheel(&mut self, position: Point, delta: ScrollDelta) {
        self.ui.handle_event(Event::Scroll {
            position,
            delta,
            modifiers: Modifiers::NONE,
            source: ScrollSource::Wheel,
        });
    }

    fn pointer(&mut self, from: Point, to: Point, button: PointerButton, modifiers: Modifiers) {
        self.ui.handle_event(Event::PointerMoved(from));
        self.ui.handle_event(Event::PointerPressed {
            position: from,
            button,
            modifiers,
        });
        self.ui.handle_event(Event::PointerMoved(to));
        self.ui.handle_event(Event::PointerReleased {
            position: to,
            button,
            modifiers,
        });
    }
}
