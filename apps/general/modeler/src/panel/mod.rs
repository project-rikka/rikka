mod history;
mod layers;
mod modifiers;
mod parts;

use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::modeler::Modeler;
use crate::workspace::Workspace;

const WIDTH: f32 = 296.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Panel {
    #[default]
    Parts,
    Modifiers,
    Layers,
    History,
}

impl Panel {
    fn all(workspace: Workspace) -> [Panel; 3] {
        match workspace {
            Workspace::Paint => [Panel::Parts, Panel::Layers, Panel::History],
            Workspace::Modelling | Workspace::Uv => {
                [Panel::Parts, Panel::Modifiers, Panel::History]
            }
        }
    }

    fn name(self) -> Label {
        match self {
            Panel::Parts => tr!("modeler.panel.parts"),
            Panel::Modifiers => tr!("modeler.panel.modifiers"),
            Panel::Layers => tr!("modeler.panel.layers"),
            Panel::History => tr!("modeler.panel.history"),
        }
    }

    /// The panel to open in a workspace that is entered with `now` open.
    pub(crate) fn usual(workspace: Workspace, now: Panel) -> Panel {
        match (workspace, now) {
            (Workspace::Paint, Panel::History) => Panel::History,
            (Workspace::Paint, _) => Panel::Layers,
            (_, Panel::Layers) => Panel::Parts,
            (_, now) => now,
        }
    }
}

pub(crate) fn side(modeler: &Modeler) -> impl View {
    let current = modeler.panel;
    let panels = Panel::all(modeler.workspace);
    let at = panels.iter().position(|panel| *panel == current);
    let at = at.unwrap_or(0);
    let body = match current {
        Panel::Parts => parts::list(modeler).any(),
        Panel::Modifiers => modifiers::stack(modeler).any(),
        Panel::Layers => layers::panel(modeler).any(),
        Panel::History => history::list(modeler).any(),
    };
    container(
        column! {
            container(
                segmented(at)
                    .segments(panels.map(Panel::name))
                    .focusless()
                    .on_select(move |modeler: &mut Modeler, at: usize| modeler.panel = panels[at])
                    .fill_width(),
            )
            .padding(Space::SNUG)
            .fill_width();
            page_stack(at, body).grow(1.0).fill_width();
        }
        .fill(),
    )
    .background(palette().surface)
    .width(WIDTH)
    .fill_height()
}
