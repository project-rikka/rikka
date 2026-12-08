use rikka_app::prelude::*;
use rikka_ui::LineEnding;
use rikka_widgets::row;

use crate::encodings;
use crate::note::Note;
use crate::notepad::Notepad;

const LINE_ENDINGS: [LineEnding; 3] = [LineEnding::Lf, LineEnding::Crlf, LineEnding::Cr];
const SPINNER: f32 = 12.0;

pub(crate) fn bar(notepad: &Notepad, note: &Note) -> impl View {
    let document = note.document();
    let ready = note.is_ready();
    let (line, column) = document.caret_line_column();
    let selected = document.selected_char_count();
    let characters = document.char_count();
    let zoom = notepad.zoom();
    let form = note.form();
    row! {
        state(note);
        if note.is_elevated() {
            motion::mark(
                "elevated",
                row! {
                    icon(MaterialSymbol::SHIELD_PERSON)
                        .extent(Length::px(SPINNER))
                        .color(palette().warning);
                    text(tr!("notepad.status.admin"))
                        .caption()
                        .color(palette().warning)
                        .no_wrap();
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center),
            );
        }
        spacer();
        if ready {
            detail(tr!("notepad.status.line", line = line + 1))
                .odometer(Counting::Value((line + 1) as f64));
            detail(tr!("notepad.status.column", column = column + 1))
                .odometer(Counting::Value((column + 1) as f64));
            if selected > 0 {
                motion::mark(
                    "selected",
                    detail(tr!("notepad.status.selected", count = selected))
                        .odometer(Counting::Value(selected as f64)),
                );
            }
            detail(tr!("notepad.status.characters", count = characters))
                .odometer(Counting::Value(characters as f64));
            button(
                detail(tr!("notepad.status.zoom", percent = zoom))
                    .odometer(Counting::Value(f64::from(zoom))),
            )
            .ghost()
            .small()
            .enabled(notepad.is_zoomed())
            .on_press(Notepad::reset_zoom)
            .tooltip(tr!("notepad.command.reset-zoom"));
            menu_button(
                motion::roll(form.line_ending.as_str(), detail(line_ending_name(form.line_ending))),
                line_ending_items,
            )
            .ghost()
            .small()
            .indicator(false)
            .enabled(note.is_editable())
            .tooltip(tr!("notepad.status.line-ending"));
            menu_button(
                motion::roll(
                    encodings::short_name(form.format).to_string(),
                    detail(encodings::short_name(form.format)),
                ),
                encoding_items,
            )
            .ghost()
            .small()
            .indicator(false)
            .enabled(note.is_ready())
            .tooltip(tr!("notepad.status.encoding"));
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(12.0, 2.0))
    .fill_width()
}

fn detail(label: impl Into<Label>) -> Text {
    text(label).caption().color(palette().text_muted).no_wrap()
}

fn state(note: &Note) -> Option<Element> {
    if note.is_writing() {
        return Some(motion::swap(
            "saving",
            row! {
                spinner().extent(Length::px(SPINNER));
                detail(tr!("notepad.status.saving"));
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        ));
    }
    if note.is_truncated() {
        return Some(motion::swap(
            "truncated",
            text(tr!("notepad.status.truncated"))
                .caption()
                .color(palette().warning)
                .no_wrap(),
        ));
    }
    None
}

fn line_ending_name(line_ending: LineEnding) -> Label {
    match line_ending {
        LineEnding::Lf => Label::from("LF"),
        LineEnding::Crlf => Label::from("CRLF"),
        LineEnding::Cr => Label::from("CR"),
    }
}

fn line_ending_described(line_ending: LineEnding) -> Label {
    match line_ending {
        LineEnding::Lf => tr!("notepad.line-ending.lf"),
        LineEnding::Crlf => tr!("notepad.line-ending.crlf"),
        LineEnding::Cr => tr!("notepad.line-ending.cr"),
    }
}

fn line_ending_items(notepad: &mut Notepad) -> Vec<MenuItem> {
    let current = notepad.active_note().map(|note| note.form().line_ending);
    LINE_ENDINGS
        .into_iter()
        .map(|line_ending| {
            menu_item(line_ending_described(line_ending))
                .selected(current == Some(line_ending))
                .on_press(move |notepad: &mut Notepad| notepad.set_line_ending(line_ending))
        })
        .collect()
}

fn encoding_items(notepad: &mut Notepad) -> Vec<MenuItem> {
    let Some(note) = notepad.active_note() else {
        return Vec::new();
    };
    let current = note.form().format;
    let saving = note.is_editable() && !note.is_saving();
    let reopening = note.can_reopen();
    vec![
        menu_item(tr!("notepad.encoding.save-with"))
            .enabled(saving)
            .items(encodings::formats().map(|format| {
                menu_item(encodings::described(format))
                    .selected(format == current)
                    .on_press(move |notepad: &mut Notepad| notepad.save_with(format))
            })),
        menu_item(tr!("notepad.encoding.reopen-with"))
            .enabled(reopening)
            .items(encodings::encodings().map(|encoding| {
                menu_item(encodings::described(rikka_text_file::Format::new(
                    encoding, false,
                )))
                .selected(encoding == current.encoding)
                .on_press(move |notepad: &mut Notepad| notepad.reopen_with(encoding))
            })),
    ]
}
