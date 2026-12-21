use files_core::ViewMode;
use rikka_app::prelude::*;
use rikka_input::Chord;

use crate::browsing::{Browsing, Commands};

pub(crate) const DELETE_FOREVER: (Key, Modifiers) = (Key::Delete, Modifiers::SHIFT);
pub(crate) const NEW_FOLDER: (Key, Modifiers) = (Key::Char('n'), Modifiers::CONTROL_SHIFT);
pub(crate) const COPY_PATH: (Key, Modifiers) = (Key::Char('c'), Modifiers::CONTROL_SHIFT);
pub(crate) const HIDDEN: (Key, Modifiers) = (Key::Char('h'), Modifiers::CONTROL);
pub(crate) const LOCATION: [(Key, Modifiers); 2] = [
    (Key::Char('l'), Modifiers::CONTROL),
    (Key::Char('d'), Modifiers::ALT),
];
pub(crate) const BACK: (Key, Modifiers) = (Key::Backspace, Modifiers::NONE);
pub(crate) const DETAILS: (Key, Modifiers) = (Key::Char('1'), Modifiers::CONTROL);
pub(crate) const ICONS: (Key, Modifiers) = (Key::Char('2'), Modifiers::CONTROL);

pub(crate) fn chord((key, modifiers): (Key, Modifiers)) -> Chord {
    Chord::new(modifiers, key)
}

pub(crate) fn label(keys: (Key, Modifiers)) -> String {
    chord(keys).to_string()
}

pub(crate) fn bind<B: Browsing + State>(window: Window<B>) -> Window<B> {
    window
        .on_command(Command::Copy, B::copy)
        .on_command(Command::Cut, B::cut)
        .on_command(Command::Paste, B::paste)
        .on_command(Command::Undo, B::undo)
        .on_command(Command::Redo, B::redo)
        .on_command(Command::Delete, B::discard)
        .on_command(Command::Rename, B::begin_rename)
        .on_command(Command::Properties, B::show_properties)
        .on_chord(DELETE_FOREVER.0, DELETE_FOREVER.1, B::confirm_delete)
        .on_chord(COPY_PATH.0, COPY_PATH.1, B::copy_path)
        .on_chord(NEW_FOLDER.0, NEW_FOLDER.1, |owner: &mut B| {
            owner.create(true)
        })
        .on_chord(HIDDEN.0, HIDDEN.1, B::toggle_hidden)
        .on_chord(LOCATION[0].0, LOCATION[0].1, edit_location::<B>)
        .on_chord(LOCATION[1].0, LOCATION[1].1, edit_location::<B>)
        .on_chord(DETAILS.0, DETAILS.1, |owner: &mut B| {
            owner.view_as(ViewMode::Details);
        })
        .on_chord(ICONS.0, ICONS.1, |owner: &mut B| {
            owner.view_as(ViewMode::Icons)
        })
}

fn edit_location<B: Browsing>(owner: &mut B) {
    owner.tab_mut().edit_path(true);
}
