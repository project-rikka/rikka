use rikka_types::{Point, Rect};
use rikka_ui::{Action, Behavior, Element, Event, EventCtx, IntoHandler, Layout, View, Widget};

use crate::dock::Dock;
use crate::island::face::Face;
use crate::island::swell::{FACE, Swell, stage};

pub(crate) struct Body {
    dock: Dock,
    face: Element,
    swell: Element,
    on_hover: Action<(bool,)>,
}

pub(crate) fn body<Marker>(
    dock: Dock,
    face: Face,
    swell: Swell,
    on_hover: impl IntoHandler<(bool,), (), Marker>,
) -> Body {
    Body {
        dock,
        face: face.build(),
        swell: swell.build(),
        on_hover: Action::new(on_hover),
    }
}

impl Widget for Body {
    type State = ();

    fn layout(&self) -> Layout {
        stage(self.dock.edge())
    }

    fn event(&self, (): &mut (), event: &Event, ctx: &mut EventCtx<'_>) {
        match event {
            Event::PointerEntered => ctx.act(&self.on_hover, (true,)),
            Event::PointerExited => ctx.act(&self.on_hover, (false,)),
            _ => {}
        }
    }

    fn behavior(&self, (): &()) -> Behavior {
        Behavior::TRACKS_HOVER
    }

    fn hit_test(&self, _bounds: Rect, _point: Point) -> bool {
        false
    }

    fn debug_name(&self) -> &'static str {
        "IslandBody"
    }
}

impl std::fmt::Debug for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Body").finish_non_exhaustive()
    }
}

impl View for Body {
    fn build(mut self) -> Element {
        let face = std::mem::replace(&mut self.face, Element::empty()).keyed(FACE);
        let swell = std::mem::replace(&mut self.swell, Element::empty());
        Element::with_children(self, vec![face, swell])
    }
}
