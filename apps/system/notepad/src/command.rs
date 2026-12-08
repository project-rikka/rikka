use std::sync::LazyLock;

use rikka_app::prelude::*;
use rikka_input::{ActionMap, Chord};
use rikka_ui::Command as Standard;
use rikka_ui::search::Step;

use crate::notepad::Notepad;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    NewTab,
    NewWindow,
    Open,
    Save,
    SaveAs,
    SaveAll,
    CloseTab,
    CloseWindow,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    Find,
    Replace,
    FindNext,
    FindPrevious,
    GoToLine,
    InsertTimeDate,
    ZoomIn,
    ZoomOut,
    ResetZoom,
    WordWrap,
    LineNumbers,
    NextTab,
    PreviousTab,
}

const CONTROL_SHIFT: Modifiers = Modifiers::CONTROL_SHIFT;

const CONTROL_ALT: Modifiers = Modifiers {
    control: true,
    alt: true,
    ..Modifiers::NONE
};

const BINDINGS: [(Modifiers, Key, Command); 26] = [
    (Modifiers::CONTROL, Key::Char('n'), Command::NewTab),
    (Modifiers::CONTROL, Key::Char('t'), Command::NewTab),
    (CONTROL_SHIFT, Key::Char('n'), Command::NewWindow),
    (Modifiers::CONTROL, Key::Char('o'), Command::Open),
    (Modifiers::CONTROL, Key::Char('s'), Command::Save),
    (CONTROL_SHIFT, Key::Char('s'), Command::SaveAs),
    (CONTROL_ALT, Key::Char('s'), Command::SaveAll),
    (Modifiers::CONTROL, Key::Char('w'), Command::CloseTab),
    (Modifiers::CONTROL, Key::F(4), Command::CloseTab),
    (CONTROL_SHIFT, Key::Char('w'), Command::CloseWindow),
    (Modifiers::CONTROL, Key::Char('f'), Command::Find),
    (Modifiers::CONTROL, Key::Char('h'), Command::Replace),
    (Modifiers::NONE, Key::F(3), Command::FindNext),
    (Modifiers::SHIFT, Key::F(3), Command::FindPrevious),
    (Modifiers::CONTROL, Key::Char('g'), Command::GoToLine),
    (Modifiers::NONE, Key::F(5), Command::InsertTimeDate),
    (Modifiers::CONTROL, Key::Char('='), Command::ZoomIn),
    (Modifiers::CONTROL, Key::Char('+'), Command::ZoomIn),
    (CONTROL_SHIFT, Key::Char('+'), Command::ZoomIn),
    (Modifiers::CONTROL, Key::Char('-'), Command::ZoomOut),
    (Modifiers::CONTROL, Key::Char('0'), Command::ResetZoom),
    (Modifiers::ALT, Key::Char('z'), Command::WordWrap),
    (Modifiers::CONTROL, Key::Tab, Command::NextTab),
    (Modifiers::CONTROL, Key::PageDown, Command::NextTab),
    (CONTROL_SHIFT, Key::Tab, Command::PreviousTab),
    (Modifiers::CONTROL, Key::PageUp, Command::PreviousTab),
];

static KEYMAP: LazyLock<ActionMap<Command>> = LazyLock::new(|| {
    BINDINGS
        .into_iter()
        .fold(ActionMap::new(), |map, (modifiers, key, command)| {
            map.bind(Chord::new(modifiers, key), command)
        })
});

impl Command {
    pub(crate) fn pressed(modifiers: Modifiers, key: Key) -> Option<Command> {
        KEYMAP.resolve(modifiers, key).copied()
    }

    pub(crate) fn from_standard(standard: Standard) -> Option<Command> {
        Some(match standard {
            Standard::Undo => Command::Undo,
            Standard::Redo => Command::Redo,
            Standard::Cut => Command::Cut,
            Standard::Copy => Command::Copy,
            Standard::Paste => Command::Paste,
            Standard::Delete => Command::Delete,
            Standard::SelectAll => Command::SelectAll,
            _ => return None,
        })
    }

    fn standard(self) -> Option<Standard> {
        Some(match self {
            Command::Undo => Standard::Undo,
            Command::Redo => Standard::Redo,
            Command::Cut => Standard::Cut,
            Command::Copy => Standard::Copy,
            Command::Paste => Standard::Paste,
            Command::Delete => Standard::Delete,
            Command::SelectAll => Standard::SelectAll,
            _ => return None,
        })
    }

    fn chord(self) -> Option<Chord> {
        match self.standard() {
            Some(standard) => Some(standard.chord()),
            None => KEYMAP.chord_for(&self),
        }
    }

    pub(crate) fn run(self, notepad: &mut Notepad) {
        match self {
            Command::NewTab => notepad.new_note(),
            Command::NewWindow => notepad.new_window(),
            Command::Open => notepad.show_open_dialog(),
            Command::Save => notepad.save(),
            Command::SaveAs => notepad.save_as(),
            Command::SaveAll => notepad.save_all(),
            Command::CloseTab => notepad.close_active(),
            Command::CloseWindow => notepad.ask_to_close_window(),
            Command::Undo => notepad.undo(),
            Command::Redo => notepad.redo(),
            Command::Cut => notepad.cut(),
            Command::Copy => notepad.copy(),
            Command::Paste => notepad.paste(),
            Command::Delete => notepad.delete(),
            Command::SelectAll => notepad.select_all(),
            Command::Find => notepad.open_find(false),
            Command::Replace => notepad.open_find(true),
            Command::FindNext => notepad.find_step(Step::Next),
            Command::FindPrevious => notepad.find_step(Step::Previous),
            Command::GoToLine => notepad.open_go_to(),
            Command::InsertTimeDate => notepad.insert_time_date(),
            Command::ZoomIn => notepad.zoom_by(1),
            Command::ZoomOut => notepad.zoom_by(-1),
            Command::ResetZoom => notepad.reset_zoom(),
            Command::WordWrap => notepad.toggle_word_wrap(),
            Command::LineNumbers => notepad.toggle_line_numbers(),
            Command::NextTab => notepad.step_tab(true),
            Command::PreviousTab => notepad.step_tab(false),
        }
    }

    pub(crate) fn enabled(self, notepad: &Notepad) -> bool {
        if notepad.prompt().is_some() {
            return false;
        }
        let ready = notepad.active_note().is_some_and(|note| note.is_ready());
        let editable = notepad.editable_note();
        let selected = notepad
            .active_note()
            .is_some_and(|note| note.is_ready() && note.document().has_selection());
        match self {
            Command::NewTab
            | Command::NewWindow
            | Command::Open
            | Command::CloseTab
            | Command::CloseWindow
            | Command::WordWrap
            | Command::LineNumbers => true,
            Command::Save | Command::SaveAs => notepad.can_save(),
            Command::SaveAll => notepad.can_save_all(),
            Command::Undo => editable.is_some_and(|note| note.document().can_undo()),
            Command::Redo => editable.is_some_and(|note| note.document().can_redo()),
            Command::Cut | Command::Delete => editable.is_some() && selected,
            Command::Copy => selected,
            Command::Paste | Command::InsertTimeDate => editable.is_some(),
            Command::SelectAll
            | Command::Find
            | Command::FindNext
            | Command::FindPrevious
            | Command::GoToLine => ready,
            Command::Replace => editable.is_some(),
            Command::ZoomIn => notepad.can_zoom_in(),
            Command::ZoomOut => notepad.can_zoom_out(),
            Command::ResetZoom => notepad.is_zoomed(),
            Command::NextTab | Command::PreviousTab => notepad.notes().len() > 1,
        }
    }

    pub(crate) fn entry(self, label: Label, notepad: &Notepad) -> MenuItem {
        let item = menu_item(label)
            .enabled(self.enabled(notepad))
            .on_press(move |notepad: &mut Notepad| self.run(notepad));
        match self.chord() {
            Some(chord) => item.shortcut(chord.to_string()),
            None => item,
        }
    }
}
