use rikka_compositor_desktop::{WindowId, Workspace};
use rikka_compositor_geometry::{Direction, Logical, Rect, Size};
use rikka_compositor_tiling::{entered, neighbour};
use rikka_compositor_types::OutputId;

use super::Windows;
use super::columns::ColumnCommand;
use super::tiling::{Dimension, Landing, Resize};
use crate::context::{WindowsCtx, windows_ref};

type Tiles = Vec<(WindowId, Rect<i32, Logical>)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TileCommand {
    Focus(Direction),
    Move(Direction),
    Resize(Dimension, Resize),
}

impl Windows {
    pub(crate) fn shown_workspace_of(&self, window: WindowId) -> Option<Workspace> {
        let workspace = self.tiling.workspace_of(window)?;
        (self.showing(workspace.output()) == Some(workspace)).then_some(workspace)
    }

    pub(crate) fn shown_tile(&self, window: WindowId) -> Option<Rect<i32, Logical>> {
        let workspace = self.shown_workspace_of(window)?;
        self.tiling
            .layout(workspace)?
            .tile_of(self.frame(workspace.output()), window)
    }

    fn shown_tiles(&self, output: OutputId) -> Tiles {
        self.showing(output)
            .and_then(|workspace| self.tiling.layout(workspace))
            .map(|layout| layout.tiles(self.frame(output)))
            .unwrap_or_default()
    }

    fn display_toward(&self, output: OutputId, direction: Direction) -> Option<OutputId> {
        let from = self.desktop.output(output)?.geometry();
        let others = self
            .desktop
            .outputs()
            .filter(|(id, _)| *id != output)
            .map(|(id, display)| (id, display.geometry()));
        neighbour(from, direction, others, |_| 0)
    }
}

fn split_off(tiles: Tiles, window: Option<WindowId>) -> (Option<Rect<i32, Logical>>, Tiles) {
    let (own, others): (Tiles, Tiles) = tiles
        .into_iter()
        .partition(|(tiled, _)| Some(*tiled) == window);
    (own.first().map(|(_, tile)| *tile), others)
}

fn tile_in(tiles: &Tiles, window: WindowId) -> Option<Rect<i32, Logical>> {
    tiles
        .iter()
        .find(|(tiled, _)| *tiled == window)
        .map(|(_, tile)| *tile)
}

impl WindowsCtx<'_> {
    pub(crate) fn steer(&mut self, command: TileCommand) -> Option<Rect<i32, Logical>> {
        if self.windows.scrolling_mode() {
            self.command_columns(ColumnCommand::Steer(command));
            return None;
        }
        if !self.windows.dwindle_mode() {
            return None;
        }
        match command {
            TileCommand::Focus(direction) => self.focus_toward(direction),
            TileCommand::Move(direction) => self.move_toward(direction),
            TileCommand::Resize(dimension, resize) => self.resize_focused(dimension, resize),
        }
    }

    fn focus_toward(&mut self, direction: Direction) -> Option<Rect<i32, Logical>> {
        let focused = windows_ref!(self).focused_window();
        let output = match focused.and_then(|window| self.windows.output_of(window)) {
            Some(output) => output,
            None => windows_ref!(self).active_output()?,
        };
        let (own, here) = split_off(self.windows.shown_tiles(output), focused);
        let floating = focused
            .and_then(|window| self.windows.desktop.window(window))
            .map(|record| Rect::new(record.geometry().centre().to_i32_round(), Size::new(1, 1)));
        let recency = &self.windows.recency;
        let rank = |window| recency.rank(window).unwrap_or(usize::MAX);
        let Some(from) = own.or(floating) else {
            let latest = here
                .iter()
                .map(|(window, _)| *window)
                .min_by_key(|window| rank(*window))?;
            self.focus_window(Some(latest));
            return tile_in(&here, latest);
        };
        if let Some(target) = neighbour(from, direction, here.iter().copied(), rank) {
            self.focus_window(Some(target));
            return tile_in(&here, target);
        }
        let next = self.windows.display_toward(output, direction)?;
        let there = self.windows.shown_tiles(next);
        match entered(from, direction, there.iter().copied(), rank) {
            Some(target) => {
                self.focus_window(Some(target));
                tile_in(&there, target)
            }
            None => {
                self.refocus(Some(next));
                Some(self.windows.usable_area(next))
            }
        }
    }

    fn move_toward(&mut self, direction: Direction) -> Option<Rect<i32, Logical>> {
        let focused = windows_ref!(self).focused_window()?;
        if self.windows.enlargements(focused).any() {
            return None;
        }
        let workspace = self.windows.shown_workspace_of(focused)?;
        let output = workspace.output();
        let (own, here) = split_off(self.windows.shown_tiles(output), Some(focused));
        let from = own?;
        let recency = &self.windows.recency;
        let rank = |window| recency.rank(window).unwrap_or(usize::MAX);
        if let Some(target) = neighbour(from, direction, here.iter().copied(), rank) {
            let swapped = self
                .windows
                .tiling
                .tree_mut(workspace)
                .is_some_and(|tree| tree.swap(&focused, &target));
            if !swapped {
                return None;
            }
            self.retile(output);
            self.windows.session_changed();
            return tile_in(&here, target);
        }
        let next = self.windows.display_toward(output, direction)?;
        let onto = self.windows.showing(next)?;
        let there = self.windows.shown_tiles(next);
        let landing = match entered(from, direction, there.iter().copied(), rank) {
            Some(target) => Landing::Toward(target, direction.opposite()),
            None => Landing::Beside(None),
        };
        if !self.transfer_tile(focused, onto, landing) {
            return None;
        }
        self.focus_window(Some(focused));
        self.windows.session_changed();
        self.windows.shown_tile(focused)
    }

    fn resize_focused(
        &mut self,
        dimension: Dimension,
        resize: Resize,
    ) -> Option<Rect<i32, Logical>> {
        let focused = windows_ref!(self).focused_window()?;
        if self.windows.enlargements(focused).any() {
            return None;
        }
        let workspace = self.windows.shown_workspace_of(focused)?;
        let output = workspace.output();
        let frame = self.windows.frame(output);
        let grown = self
            .windows
            .tiling
            .on_mut(workspace)
            .is_some_and(|layout| layout.grow(frame, focused, dimension, resize));
        if !grown {
            return None;
        }
        self.retile(output);
        self.windows.session_changed();
        self.windows.shown_tile(focused)
    }
}
