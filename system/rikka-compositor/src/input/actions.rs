use rikka_compositor_geometry::{Direction, Logical, Rect};
use rikka_compositor_scrolling::Side;
use rikka_session::shortcuts::{Activation, Shortcut};
use rikka_xdg::Terminals;

use super::KeyAction;
use crate::context::InputCtx;
use crate::context::{SessionRef, session_ctx, session_ref, windows_ctx, windows_ref};
use crate::session::DESKTOP_NAME;
use crate::windows::{ColumnCommand, Dimension, DwindleCommand, Enlargement, Resize, TileCommand};

const TERMINAL_THREAD: &str = "rikka-terminal-spawn";

impl SessionRef<'_> {
    fn spawn_terminal(&self) {
        let environment = self.session_environment();
        let spawned = std::thread::Builder::new()
            .name(TERMINAL_THREAD.to_owned())
            .spawn(move || {
                let Some(terminal) = Terminals::session()
                    .map(|terminals| terminals.desktops([DESKTOP_NAME]))
                    .and_then(|terminals| terminals.preferred())
                else {
                    return tracing::warn!("no terminal emulator found");
                };
                let Some(mut command) = terminal.launch().command() else {
                    return tracing::warn!("{} has no command to run", terminal.entry().id);
                };
                if let Some(home) = rikka_dirs::home() {
                    command.current_dir(home);
                }
                for (name, value) in environment {
                    match value {
                        Some(value) => command.env(name, value),
                        None => command.env_remove(name),
                    };
                }
                if let Err(error) = rikka_open::spawn_detached(&mut command) {
                    tracing::warn!("cannot start {}: {error}", terminal.entry().id);
                }
            });
        if let Err(error) = spawned {
            tracing::warn!("cannot start {TERMINAL_THREAD}: {error}");
        }
    }
}

impl InputCtx<'_> {
    pub(crate) fn run_key_actions(&mut self) {
        for action in std::mem::take(&mut self.input.actions) {
            match action {
                KeyAction::Run(shortcut) => self.run_shortcut(shortcut),
                KeyAction::SwitchVt(vt) => self.backend.switch_vt(vt),
                KeyAction::Switched(target) => windows_ctx!(self).switched(target),
            }
        }
    }

    fn run_shortcut(&mut self, shortcut: Shortcut) {
        match shortcut {
            Shortcut::Quit => {
                tracing::info!("quit requested via keybinding");
                self.core.stop();
            }
            Shortcut::StopDesktop => session_ctx!(self).stop_desktop(),
            Shortcut::CloseWindow => {
                if let Some(window) = windows_ref!(self).focused_window() {
                    windows_ctx!(self).close_window(window);
                }
            }
            Shortcut::ToggleFullscreen => {
                if let Some(window) = windows_ref!(self).focused_window() {
                    windows_ctx!(self).toggle(window, Enlargement::Fullscreen);
                }
            }
            Shortcut::ToggleMaximize => {
                if let Some(window) = windows_ref!(self).focused_window() {
                    windows_ctx!(self).toggle(window, Enlargement::Maximized);
                }
            }
            Shortcut::ToggleFloating => {
                if let Some(window) = windows_ref!(self).focused_window() {
                    windows_ctx!(self).toggle_floating(window);
                }
            }
            Shortcut::SwitchWindows | Shortcut::SwitchWindowsBack => {}
            Shortcut::FocusLeft => self.steer(TileCommand::Focus(Direction::Left)),
            Shortcut::FocusRight => self.steer(TileCommand::Focus(Direction::Right)),
            Shortcut::FocusUp => self.steer(TileCommand::Focus(Direction::Up)),
            Shortcut::FocusDown => self.steer(TileCommand::Focus(Direction::Down)),
            Shortcut::MoveLeft => self.steer(TileCommand::Move(Direction::Left)),
            Shortcut::MoveRight => self.steer(TileCommand::Move(Direction::Right)),
            Shortcut::MoveUp => self.steer(TileCommand::Move(Direction::Up)),
            Shortcut::MoveDown => self.steer(TileCommand::Move(Direction::Down)),
            Shortcut::ResizeWider => {
                self.steer(TileCommand::Resize(Dimension::Width, Resize::Grow))
            }
            Shortcut::ResizeNarrower => {
                self.steer(TileCommand::Resize(Dimension::Width, Resize::Shrink))
            }
            Shortcut::ResizeTaller => {
                self.steer(TileCommand::Resize(Dimension::Height, Resize::Grow))
            }
            Shortcut::ResizeShorter => {
                self.steer(TileCommand::Resize(Dimension::Height, Resize::Shrink))
            }
            Shortcut::ToggleSplit => self.command_dwindle(DwindleCommand::ToggleSplit),
            Shortcut::SwapSplit => self.command_dwindle(DwindleCommand::SwapSplit),
            Shortcut::PreselectLeft => {
                self.command_dwindle(DwindleCommand::Preselect(Direction::Left))
            }
            Shortcut::PreselectRight => {
                self.command_dwindle(DwindleCommand::Preselect(Direction::Right))
            }
            Shortcut::PreselectUp => self.command_dwindle(DwindleCommand::Preselect(Direction::Up)),
            Shortcut::PreselectDown => {
                self.command_dwindle(DwindleCommand::Preselect(Direction::Down))
            }
            Shortcut::MoveToRoot => self.command_dwindle(DwindleCommand::MoveToRoot),
            Shortcut::EqualizeSplits => self.command_dwindle(DwindleCommand::EqualizeSplits),
            Shortcut::ConsumeOrExpelLeft => {
                windows_ctx!(self).command_columns(ColumnCommand::ConsumeOrExpel(Side::Left));
            }
            Shortcut::ConsumeOrExpelRight => {
                windows_ctx!(self).command_columns(ColumnCommand::ConsumeOrExpel(Side::Right));
            }
            Shortcut::SwitchColumnWidth => {
                windows_ctx!(self).command_columns(ColumnCommand::CycleWidth)
            }
            Shortcut::SpawnTerminal => session_ref!(self).spawn_terminal(),
            Shortcut::ShowWorkspace(number) => {
                windows_ctx!(self).show_workspace(usize::from(number))
            }
            Shortcut::MoveToWorkspace(number) => {
                windows_ctx!(self).send_to_workspace(usize::from(number))
            }
            Shortcut::ToggleOverview
            | Shortcut::EditDesk
            | Shortcut::ToggleLauncher
            | Shortcut::ToggleKeyboard
            | Shortcut::ClipboardHistory
            | Shortcut::EmojiPicker
            | Shortcut::ScreenshotScreen
            | Shortcut::ScreenshotRegion
            | Shortcut::RecordScreen
            | Shortcut::RecordRegion
            | Shortcut::SaveReplay
            | Shortcut::ChooseReplay
            | Shortcut::ToggleTranslate
            | Shortcut::TranslateRegion
            | Shortcut::ColorPicker
            | Shortcut::ScanCode
            | Shortcut::LockScreen
            | Shortcut::RaiseVolume
            | Shortcut::LowerVolume
            | Shortcut::RaiseVolumeFinely
            | Shortcut::LowerVolumeFinely
            | Shortcut::ToggleMute
            | Shortcut::ToggleMicrophone
            | Shortcut::PlayPause
            | Shortcut::PauseMedia
            | Shortcut::StopMedia
            | Shortcut::NextTrack
            | Shortcut::PreviousTrack
            | Shortcut::SeekForward
            | Shortcut::SeekBackward
            | Shortcut::RaiseBrightness
            | Shortcut::LowerBrightness
            | Shortcut::RaiseBrightnessFinely
            | Shortcut::LowerBrightnessFinely
            | Shortcut::RaiseKeyboardLight
            | Shortcut::LowerKeyboardLight
            | Shortcut::ToggleKeyboardLight => {
                let output = self.pointed_output();
                self.session.announce(&Activation { shortcut, output });
            }
        }
    }

    fn pointed_output(&self) -> Option<String> {
        let output = self.outputs.published_at(self.cursor.position())?;
        self.outputs.wayland().name(output).map(str::to_owned)
    }

    fn steer(&mut self, command: TileCommand) {
        let attended = windows_ctx!(self).steer(command);
        self.keep_pointer_on(attended);
    }

    fn command_dwindle(&mut self, command: DwindleCommand) {
        let attended = windows_ctx!(self).command_dwindle(command);
        self.keep_pointer_on(attended);
    }

    fn keep_pointer_on(&mut self, attended: Option<Rect<i32, Logical>>) {
        let Some(area) = attended else {
            return;
        };
        if !self.windows.rules().mode.focus_follows_pointer()
            || area.to_f64().contains(self.cursor.position())
        {
            return;
        }
        self.warp_pointer(area.centre());
    }
}
