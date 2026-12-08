use rikka_compositor_desktop::WindowId;
use rikka_compositor_geometry::{Direction, Logical, Rect};
use rikka_compositor_tiling::Preselection;

use super::Windows;
use crate::context::{WindowsCtx, windows_ref};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DwindleCommand {
    ToggleSplit,
    SwapSplit,
    Preselect(Direction),
    MoveToRoot,
    EqualizeSplits,
}

impl Windows {
    pub(crate) fn preselected(&self) -> impl Iterator<Item = Preselection<WindowId>> + '_ {
        self.tiling.preselections().filter(|preselection| {
            self.desktop
                .window(preselection.window)
                .is_some_and(|record| record.visibility().shown())
                && !self.enlargements(preselection.window).any()
        })
    }
}

impl WindowsCtx<'_> {
    pub(crate) fn command_dwindle(
        &mut self,
        command: DwindleCommand,
    ) -> Option<Rect<i32, Logical>> {
        if !self.windows.dwindle_mode() {
            return None;
        }
        let focused = windows_ref!(self).focused_window()?;
        let workspace = self.windows.shown_workspace_of(focused)?;
        let tree = self.windows.tiling.tree_mut(workspace)?;
        let changed = match command {
            DwindleCommand::ToggleSplit => tree.toggle_split(&focused),
            DwindleCommand::SwapSplit => tree.swap_split(&focused),
            DwindleCommand::Preselect(direction) => tree.preselect(&focused, direction),
            DwindleCommand::MoveToRoot => tree.move_to_root(&focused),
            DwindleCommand::EqualizeSplits => tree.equalize(),
        };
        if !changed {
            return None;
        }
        let output = workspace.output();
        if let DwindleCommand::Preselect(_) = command {
            self.redraw(output);
            return None;
        }
        self.retile(output);
        self.windows.session_changed();
        self.windows.shown_tile(focused)
    }
}
