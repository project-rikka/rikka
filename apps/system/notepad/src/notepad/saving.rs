use std::path::{Path, PathBuf};

use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse};
use rikka_file_admin::Access;
use rikka_text_file::Stamp;

use super::{Notepad, everything_filter, text_filter};
use crate::note::{Note, NoteId, Notice, Written};

const EXTENSION: &str = "txt";
const NAME_CHARACTERS: usize = 60;

impl Notepad {
    pub(crate) fn can_save(&self) -> bool {
        self.active_note().is_some_and(savable)
    }

    pub(crate) fn can_save_all(&self) -> bool {
        self.notes
            .iter()
            .any(|note| savable(note) && note.is_modified())
    }

    pub(crate) fn save(&mut self) {
        if let Some(id) = self.active_note().map(Note::id) {
            self.save_note(id);
        }
    }

    pub(crate) fn save_as(&mut self) {
        if let Some(id) = self
            .active_note()
            .filter(|note| savable(note))
            .map(Note::id)
        {
            self.ask_path(id);
        }
    }

    pub(crate) fn save_all(&mut self) {
        let (named, untitled): (Vec<&Note>, Vec<&Note>) = self
            .notes
            .iter()
            .filter(|note| savable(note) && note.is_modified())
            .partition(|note| note.path().is_some());
        let named: Vec<NoteId> = named.into_iter().map(Note::id).collect();
        self.queued = untitled.into_iter().map(Note::id).collect();
        for id in named {
            self.write(id);
        }
        self.save_next_queued();
    }

    pub(super) fn save_note(&mut self, id: NoteId) -> bool {
        let Some(note) = self.note(id).filter(|note| savable(note)) else {
            return false;
        };
        match note.path() {
            Some(_) => self.write(id),
            None => self.ask_path(id),
        }
        true
    }

    fn save_next_queued(&mut self) {
        while !self.queued.is_empty() {
            let id = self.queued.remove(0);
            if self.note(id).is_some_and(Note::is_modified) {
                self.select_note(id);
                self.ask_path(id);
                return;
            }
        }
    }

    fn write(&mut self, id: NoteId) {
        if let Some((written, text)) = self.note_mut(id).and_then(Note::writing) {
            persist(id, written, text);
        }
    }

    fn write_to(&mut self, id: NoteId, path: PathBuf) {
        if let Some(note) = self.note_mut(id) {
            let (written, text) = note.writing_to(path, None);
            persist(id, written, text);
        }
    }

    pub(crate) fn save_as_admin(&mut self, id: NoteId) {
        let Some(note) = self.note_mut(id).filter(|note| savable(note)) else {
            return;
        };
        let Some(Notice::SaveDenied(path)) = note.notice().cloned() else {
            return;
        };
        let (written, text) = note.writing_to(path, Some(Access::Admin));
        persist(id, written, text);
    }

    fn wrote(&mut self, id: NoteId, written: Written, result: rikka_text_file::Result<Stamp>) {
        let Some(note) = self.note_mut(id) else {
            skip_view();
            return;
        };
        let previous = note.path().map(Path::to_path_buf);
        let saved = note.wrote(written, result);
        let recheck = note.take_recheck();
        let current = note.path().map(Path::to_path_buf);
        if saved && previous != current {
            if let Some(previous) = &previous {
                self.watching.unwatch(previous);
            }
            if let Some(current) = current {
                self.watching.watch(&current);
                self.folder = current.parent().map(Path::to_path_buf);
                self.note_recent(current);
            }
        }
        if recheck {
            self.check_disk(id);
        }
        self.resolve_prompt(id, saved);
    }

    fn ask_path(&mut self, id: NoteId) {
        let Some(note) = self.note(id) else {
            return;
        };
        let chooser = Chooser::save(tr!("notepad.save.title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("notepad.save.accept").to_string())
            .current_name(suggested_name(note))
            .filter(text_filter())
            .filter(everything_filter());
        let folder = note
            .path()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| self.folder.clone());
        let chooser = match folder {
            Some(folder) => chooser.current_folder(folder),
            None => chooser,
        };
        if let Some(note) = self.note_mut(id) {
            note.choose_path();
        }
        spawn_blocking(
            move || chooser.run(),
            move |notepad: &mut Notepad, response: rikka_dialog::Result<ChooserResponse>| {
                notepad.answered_path(id, response);
            },
        );
    }

    fn answered_path(&mut self, id: NoteId, response: rikka_dialog::Result<ChooserResponse>) {
        match response {
            Ok(ChooserResponse::Files(paths)) => match paths.into_iter().next() {
                Some(path) => self.save_to(id, path),
                None => self.stop_saving(id),
            },
            Ok(ChooserResponse::Cancelled) => self.stop_saving(id),
            Err(error) => {
                self.stop_saving(id);
                self.notice = Some(tr!("notepad.save.unasked", reason = &error.to_string()));
            }
        }
    }

    fn save_to(&mut self, id: NoteId, path: PathBuf) {
        let holder = self
            .position(&path)
            .filter(|index| self.notes[*index].id() != id);
        if let Some(index) = holder {
            let other = &self.notes[index];
            if other.is_modified() || other.is_busy() {
                self.notice = Some(tr!(
                    "notepad.save.open-elsewhere",
                    name = other.name().as_str()
                ));
                self.stop_saving(id);
                return;
            }
            drop(self.remove(index));
        }
        self.write_to(id, path);
        self.save_next_queued();
    }

    fn stop_saving(&mut self, id: NoteId) {
        if let Some(note) = self.note_mut(id) {
            note.stop_choosing();
        }
        self.queued.clear();
        self.abandon_prompt(id);
    }
}

fn savable(note: &Note) -> bool {
    note.is_editable() && !note.is_saving()
}

fn persist(id: NoteId, written: Written, text: String) {
    let path = written.path.clone();
    let format = written.form.format;
    let access = written.access;
    spawn_blocking(
        move || access.write_text(&path, &text, format),
        move |notepad: &mut Notepad, result: rikka_text_file::Result<Stamp>| {
            notepad.wrote(id, written.clone(), result);
        },
    );
}

fn suggested_name(note: &Note) -> String {
    if let Some(name) = note.path().and_then(Path::file_name) {
        return name.to_string_lossy().into_owned();
    }
    let first = note.document().line_prefix(0, NAME_CHARACTERS);
    let stem = rikka_format::safe_file_name(first.trim())
        .unwrap_or_else(|| tr!("notepad.untitled").to_string());
    format!("{stem}.{EXTENSION}")
}
