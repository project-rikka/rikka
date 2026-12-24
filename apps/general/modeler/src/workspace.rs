use rikka_app::prelude::*;

use crate::modeler::{Modeler, Until};
use crate::panel::Panel;
use crate::tool::Tool;

/// What the window is laid out for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Workspace {
    #[default]
    Modelling,
    Uv,
    Paint,
}

impl Workspace {
    pub(crate) const ALL: [Workspace; 3] = [Workspace::Modelling, Workspace::Uv, Workspace::Paint];

    pub(crate) fn name(self) -> Label {
        match self {
            Workspace::Modelling => tr!("modeler.workspace.modelling"),
            Workspace::Uv => tr!("modeler.workspace.uv"),
            Workspace::Paint => tr!("modeler.workspace.paint"),
        }
    }

    /// The tools the rail offers.
    pub(crate) fn tools(self) -> &'static [Tool] {
        match self {
            Workspace::Modelling => &Tool::ALL,
            Workspace::Uv => &Tool::LAYOUT,
            Workspace::Paint => &Tool::PAINT,
        }
    }
}

impl Modeler {
    pub(crate) fn go_to(&mut self, workspace: Workspace) {
        self.once(Until::Painted, move |modeler| modeler.turn_to(workspace));
    }

    fn turn_to(&mut self, workspace: Workspace) {
        if self.workspace == workspace {
            return;
        }
        self.drop_moving();
        let was_painting = self.paints();
        self.workspace = workspace;
        if let ([first, ..], false) = (workspace.tools(), workspace.tools().contains(&self.tool)) {
            self.tool = *first;
        }
        self.panel = Panel::usual(workspace, self.panel);
        if was_painting {
            self.leave_painting();
        }
        match (workspace, self.editing.is_some()) {
            (Workspace::Paint, _) => {
                self.editing = None;
                self.put_painting_up();
            }
            (Workspace::Uv, false) => self.start_editing(),
            _ => self.lay_out(None),
        }
    }
}

pub(crate) fn switcher(modeler: &Modeler) -> impl View {
    let current = modeler.workspace;
    let at = Workspace::ALL.iter().position(|one| *one == current);
    segmented(at.unwrap_or(0))
        .segments(Workspace::ALL.map(Workspace::name))
        .focusless()
        .control_size(ControlSize::Small)
        .on_select(|modeler: &mut Modeler, at: usize| modeler.go_to(Workspace::ALL[at]))
}
