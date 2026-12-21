use rikka_app::prelude::*;

use crate::browsing::keys::{self, BACK};
use crate::window::WindowState;

pub(crate) fn bind(window: Window<WindowState>) -> Window<WindowState> {
    let bound = keys::bind(window)
        .on_command(Command::Back, WindowState::back)
        .on_command(Command::Forward, WindowState::forward)
        .on_command(Command::Up, WindowState::up)
        .on_command(Command::Home, WindowState::home)
        .on_command(Command::Refresh, WindowState::refresh_active)
        .on_command(Command::SelectAll, WindowState::select_all)
        .on_command(Command::SelectNone, WindowState::select_none)
        .on_command(Command::Find, WindowState::seek)
        .on_command(Command::New, WindowState::new_window)
        .on_command(Command::NewTab, WindowState::new_tab)
        .on_command(Command::Close, WindowState::close_active_tab)
        .on_command(Command::NextTab, WindowState::next_tab)
        .on_command(Command::PreviousTab, WindowState::previous_tab)
        .on_chord(BACK.0, BACK.1, WindowState::back);
    ('1'..='9')
        .enumerate()
        .fold(bound, |bound, (index, digit)| {
            bound.on_chord(
                Key::Char(digit),
                Modifiers::ALT,
                move |window: &mut WindowState| {
                    window.nth_tab(index);
                },
            )
        })
}
