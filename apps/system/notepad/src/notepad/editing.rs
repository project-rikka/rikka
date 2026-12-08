use std::time::{SystemTime, UNIX_EPOCH};

use notepad_preferences::Font;
use rikka_app::prelude::*;
use rikka_encoding::Encoding;
use rikka_text_file::Format;
use rikka_ui::LineEnding;
use rikka_ui::clipboard;
use rikka_ui::search::{Action, Step};

use super::{Notepad, Prompt};
use crate::go_to::GoTo;
use crate::note::{Note, Reading};

pub(super) const ZOOM_DEFAULT: u16 = 100;
const ZOOM_SMALLEST: u16 = 10;
const ZOOM_LARGEST: u16 = 500;
const ZOOM_STEP: i32 = 10;

impl Notepad {
    pub(crate) fn zoom(&self) -> u16 {
        self.zoom
    }

    pub(crate) fn can_zoom_in(&self) -> bool {
        self.zoom < ZOOM_LARGEST
    }

    pub(crate) fn can_zoom_out(&self) -> bool {
        self.zoom > ZOOM_SMALLEST
    }

    pub(crate) fn is_zoomed(&self) -> bool {
        self.zoom != ZOOM_DEFAULT
    }

    pub(crate) fn zoom_by(&mut self, steps: i32) {
        let zoom = i32::from(self.zoom).saturating_add(steps.saturating_mul(ZOOM_STEP));
        let zoom = zoom.clamp(i32::from(ZOOM_SMALLEST), i32::from(ZOOM_LARGEST));
        self.set_zoom(u16::try_from(zoom).unwrap_or(ZOOM_DEFAULT));
    }

    pub(crate) fn reset_zoom(&mut self) {
        self.set_zoom(ZOOM_DEFAULT);
    }

    fn set_zoom(&mut self, zoom: u16) {
        if zoom == self.zoom {
            skip_view();
            return;
        }
        self.zoom = zoom;
    }

    pub(crate) fn toggle_word_wrap(&mut self) {
        motion::reshape();
        self.presentation.word_wrap = !self.presentation.word_wrap;
        self.preferences.set_word_wrap(self.presentation.word_wrap);
    }

    pub(crate) fn toggle_line_numbers(&mut self) {
        motion::reshape();
        self.presentation.line_numbers = !self.presentation.line_numbers;
        self.preferences
            .set_line_numbers(self.presentation.line_numbers);
    }

    pub(crate) fn set_font(&mut self, font: Font) {
        if font == self.presentation.font {
            skip_view();
            return;
        }
        motion::reshape();
        self.presentation.font = font;
        self.preferences.set_font(font);
    }

    pub(super) fn follow_preferences(&mut self, announcement: &rikka_settings::seam::Announcement) {
        let presentation = self
            .preferences
            .apply(announcement)
            .then(|| self.preferences.presentation());
        match presentation {
            Some(presentation) if presentation != self.presentation => {
                motion::reshape();
                self.presentation = presentation;
            }
            Some(_) | None => skip_view(),
        }
    }

    pub(crate) fn editable_note(&self) -> Option<&Note> {
        self.active_note().filter(|note| note.is_editable())
    }

    pub(crate) fn undo(&mut self) {
        if let Some(note) = self.editable_note() {
            note.document().undo();
            note.document().reveal_caret();
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(note) = self.editable_note() {
            note.document().redo();
            note.document().reveal_caret();
        }
    }

    pub(crate) fn copy(&mut self) {
        if let Some(note) = self.active_note().filter(|note| note.is_ready()) {
            clipboard::set_text(&note.document().selected_text());
        }
        skip_view();
    }

    pub(crate) fn cut(&mut self) {
        if let Some(note) = self.editable_note() {
            clipboard::set_text(&note.document().selected_text());
            note.document().delete_selection();
        }
    }

    pub(crate) fn paste(&mut self) {
        clipboard::read_text(|notepad: &mut Notepad, text: Option<String>| {
            let (Some(note), Some(text)) = (notepad.editable_note(), text) else {
                skip_view();
                return;
            };
            note.document().insert(text);
            note.document().reveal_caret();
        });
        skip_view();
    }

    pub(crate) fn delete(&mut self) {
        if let Some(note) = self.editable_note() {
            note.document().delete_selection();
        }
    }

    pub(crate) fn select_all(&mut self) {
        if let Some(note) = self.active_note().filter(|note| note.is_ready()) {
            note.document().select_all();
        }
    }

    pub(crate) fn insert_time_date(&mut self) {
        let Some(note) = self.editable_note() else {
            return;
        };
        let Some(seconds) = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
        else {
            return;
        };
        note.document()
            .insert(rikka_format::format_timestamp(seconds));
        note.document().reveal_caret();
    }

    pub(crate) fn is_finding(&self) -> bool {
        self.active_note()
            .is_some_and(|note| note.search().is_open())
    }

    pub(crate) fn open_find(&mut self, replacing: bool) {
        let Some(note) = self.active_note().filter(|note| note.is_ready()) else {
            return;
        };
        let selected = note.document().selected_text();
        let seed = Some(selected.as_str())
            .filter(|selected| !selected.is_empty() && !selected.contains('\n'));
        match replacing && note.is_editable() {
            true => note.search().open_replacing(seed),
            false => note.search().open(seed),
        }
    }

    pub(crate) fn find(&mut self, action: Action) {
        if let Some(note) = self.active_note() {
            note.search().act(action);
        }
    }

    pub(crate) fn find_step(&mut self, step: Step) {
        match self.is_finding() {
            true => self.find(Action::Step(step)),
            false => self.open_find(false),
        }
    }

    pub(crate) fn open_go_to(&mut self) {
        let Some(note) = self.active_note().filter(|note| note.is_ready()) else {
            return;
        };
        let (line, _) = note.document().caret_line_column();
        self.prompt = Some(Prompt::GoTo(GoTo::new(line + 1)));
    }

    pub(crate) fn go_to(&mut self) {
        let (Some(Prompt::GoTo(go_to)), Some(note)) = (&self.prompt, self.active_note()) else {
            return;
        };
        let Some(line) = go_to.line(note.document().line_count()) else {
            skip_view();
            return;
        };
        note.document().edit(|content| {
            let start = content.line_start(line);
            content.place_caret(start, false)
        });
        note.document().reveal_caret();
        self.prompt = None;
    }

    pub(crate) fn dismiss_go_to(&mut self) {
        if matches!(self.prompt, Some(Prompt::GoTo(_))) {
            self.prompt = None;
        }
    }

    pub(crate) fn set_line_ending(&mut self, line_ending: LineEnding) {
        if let Some(note) = self.active_note_mut().filter(|note| note.is_editable()) {
            note.set_line_ending(line_ending);
        }
    }

    pub(crate) fn save_with(&mut self, format: Format) {
        let Some(note) = self
            .active_note_mut()
            .filter(|note| note.is_editable() && !note.is_saving())
        else {
            return;
        };
        note.set_format(format);
        let id = note.id();
        self.save_note(id);
    }

    pub(crate) fn reopen_with(&mut self, encoding: &'static Encoding) {
        let Some(note) = self.active_note_mut().filter(|note| note.can_reopen()) else {
            return;
        };
        note.reopen(encoding);
        let id = note.id();
        self.load(id, Reading::Reopen);
    }
}
