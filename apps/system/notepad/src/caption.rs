use notepad_preferences::Font;
use rikka_app::prelude::*;
use rikka_types::Choice;
use rikka_widgets::row;

use crate::command::Command;
use crate::note::Note;
use crate::notepad::Notepad;
use crate::window;

const GLYPH: f32 = 18.0;
const TABS: &str = "rikka.notepad.tab";

pub(crate) fn bar(notepad: &Notepad) -> Option<CaptionBar> {
    let leading = row! {
        icon(MaterialSymbol::EDIT_NOTE)
            .extent(Length::px(GLYPH))
            .color(palette().accent);
        menus(notepad);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center);
    Some(caption().leading(leading).fill(strip(notepad)).into())
}

fn menus(notepad: &Notepad) -> MenuBar {
    let entry = |command: Command, label: Label| command.entry(label, notepad);
    menu_bar()
        .menu(
            tr!("notepad.menu.file"),
            [
                entry(Command::NewTab, tr!("notepad.command.new-tab")),
                entry(Command::NewWindow, tr!("notepad.command.new-window")),
                entry(Command::Open, tr!("notepad.command.open")),
                menu_item(tr!("notepad.command.recent"))
                    .enabled(!notepad.recent().is_empty() && notepad.prompt().is_none())
                    .items(recent_items(notepad)),
                menu_separator(),
                entry(Command::Save, tr!("notepad.command.save")),
                entry(Command::SaveAs, tr!("notepad.command.save-as")),
                entry(Command::SaveAll, tr!("notepad.command.save-all")),
                menu_separator(),
                entry(Command::CloseTab, tr!("notepad.command.close-tab")),
                entry(Command::CloseWindow, tr!("notepad.command.close-window")),
            ],
        )
        .menu(
            tr!("notepad.menu.edit"),
            [
                entry(Command::Undo, tr!("notepad.command.undo")),
                entry(Command::Redo, tr!("notepad.command.redo")),
                menu_separator(),
                entry(Command::Cut, tr!("notepad.command.cut")),
                entry(Command::Copy, tr!("notepad.command.copy")),
                entry(Command::Paste, tr!("notepad.command.paste")),
                entry(Command::Delete, tr!("notepad.command.delete")),
                menu_separator(),
                entry(Command::Find, tr!("notepad.command.find")),
                entry(Command::FindNext, tr!("notepad.command.find-next")),
                entry(Command::FindPrevious, tr!("notepad.command.find-previous")),
                entry(Command::Replace, tr!("notepad.command.replace")),
                entry(Command::GoToLine, tr!("notepad.command.go-to-line")),
                menu_separator(),
                entry(Command::SelectAll, tr!("notepad.command.select-all")),
                entry(Command::InsertTimeDate, tr!("notepad.command.time-date")),
            ],
        )
        .menu(
            tr!("notepad.menu.view"),
            [
                menu_item(tr!("notepad.command.zoom")).items([
                    entry(Command::ZoomIn, tr!("notepad.command.zoom-in")),
                    entry(Command::ZoomOut, tr!("notepad.command.zoom-out")),
                    entry(Command::ResetZoom, tr!("notepad.command.reset-zoom")),
                ]),
                menu_separator(),
                entry(Command::WordWrap, tr!("notepad.command.word-wrap"))
                    .selected(notepad.presentation().word_wrap),
                entry(Command::LineNumbers, tr!("notepad.command.line-numbers"))
                    .selected(notepad.presentation().line_numbers),
                menu_item(tr!("notepad.command.font")).choices(
                    Font::ALL.iter().map(|font| font_name(*font)),
                    Font::ALL
                        .iter()
                        .position(|font| *font == notepad.presentation().font),
                    |notepad: &mut Notepad, index: usize| {
                        if let Some(font) = Font::ALL.get(index) {
                            notepad.set_font(*font);
                        }
                    },
                ),
                menu_separator(),
                entry(Command::NextTab, tr!("notepad.command.next-tab")),
                entry(Command::PreviousTab, tr!("notepad.command.previous-tab")),
            ],
        )
}

fn font_name(font: Font) -> Label {
    match font {
        Font::Monospace => tr!("notepad.font.monospace"),
        Font::Proportional => tr!("notepad.font.proportional"),
    }
}

fn recent_items(notepad: &Notepad) -> Vec<MenuItem> {
    notepad
        .recent()
        .iter()
        .map(|file| {
            let path = file.path.clone();
            menu_item(path.display().to_string())
                .on_press(move |notepad: &mut Notepad| notepad.open_recent(path.clone()))
        })
        .collect()
}

fn strip(notepad: &Notepad) -> Element {
    tabs(notepad.active_index())
        .items(notepad.notes().iter().map(strip_tab))
        .in_caption()
        .on_select(|notepad: &mut Notepad, index| notepad.select(index))
        .on_close(|notepad: &mut Notepad, index| notepad.close(index))
        .on_new(Notepad::new_note)
        .transfers(
            Transfer::group(TABS)
                .take(|notepad: &mut Notepad, index| notepad.take(index))
                .insert(|notepad: &mut Notepad, at, note| notepad.land(at, note))
                .tear_off(
                    |_notepad: &mut Notepad, note: Note| open_window(window::holding(note)),
                    false,
                ),
        )
        .on_finished(Notepad::settled)
        .build()
}

fn strip_tab(note: &Note) -> rikka_widgets::Tab {
    rikka_widgets::tab(note.title()).icon(MaterialSymbol::DESCRIPTION)
}
