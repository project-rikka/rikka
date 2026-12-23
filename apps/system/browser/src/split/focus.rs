use rikka_app::prelude::*;
use rikka_ui::Action;

use crate::shell::Shell;
use browser_model::TabId;

pub(crate) fn pane_focus(content: impl View, tab: TabId) -> Element {
    Element::with_children(
        PaneFocus {
            tab,
            focus: Action::new(move |shell: &mut Shell| shell.focus_pane(tab)),
        },
        vec![content.build()],
    )
}

struct PaneFocus {
    tab: TabId,
    focus: Action,
}

impl Widget for PaneFocus {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::column().size(Length::FILL, Length::FILL)
    }

    fn event(&self, (): &mut (), event: &Event, ctx: &mut EventCtx<'_>) {
        if let Event::PointerPressed { .. } = event {
            ctx.act(&self.focus, ());
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.tab == other.tab && self.focus == other.focus
    }

    fn debug_name(&self) -> &'static str {
        "PaneFocus"
    }
}
