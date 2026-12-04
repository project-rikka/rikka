use rikka_app::prelude::*;
use rikka_ui::{Element, Handler, Layout};

pub(crate) fn aimed(aim: Handler, body: impl View) -> Element {
    Element::with_children(Aimed { aim }, vec![body.build()])
}

struct Aimed {
    aim: Handler,
}

impl Widget for Aimed {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::column()
    }

    fn event(&self, (): &mut (), event: &Event, ctx: &mut EventCtx<'_>) {
        if let Event::PointerPressed {
            button: PointerButton::Secondary,
            ..
        } = event
        {
            ctx.call(&self.aim, ());
        }
    }

    fn debug_name(&self) -> &'static str {
        "Aimed"
    }
}
