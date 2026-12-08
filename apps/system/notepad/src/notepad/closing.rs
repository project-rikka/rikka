use rikka_app::prelude::*;

use super::{Notepad, Prompt};
use crate::note::{Note, NoteId};

impl Notepad {
    pub(crate) fn prompted_note(&self) -> Option<&Note> {
        match &self.prompt {
            Some(Prompt::Unsaved(queue)) => self.note(queue.asking()),
            Some(Prompt::GoTo(_)) | None => None,
        }
    }

    pub(crate) fn close(&mut self, index: usize) {
        if self.prompt.is_some() {
            return;
        }
        let Some(note) = self.notes.get(index) else {
            return;
        };
        match note.is_modified() {
            true => self.ask(UnsavedQueue::new([note.id()], Closing::Tab)),
            false => {
                drop(self.remove(index));
                self.close_if_empty();
            }
        }
    }

    pub(crate) fn close_active(&mut self) {
        self.close(self.active);
    }

    pub(crate) fn ask_to_close_window(&mut self) {
        match &self.prompt {
            Some(Prompt::Unsaved(_)) => return,
            Some(Prompt::GoTo(_)) => self.prompt = None,
            None => {}
        }
        let modified = self
            .notes
            .iter()
            .filter(|note| note.is_modified())
            .map(Note::id);
        match UnsavedQueue::new(modified, Closing::Window) {
            Some(queue) => self.ask(Some(queue)),
            None => request_window(WindowRequest::Close),
        }
    }

    fn ask(&mut self, queue: Option<UnsavedQueue<NoteId>>) {
        if let Some(queue) = &queue {
            self.select_note(queue.asking());
        }
        self.prompt = queue.map(Prompt::Unsaved);
    }

    pub(crate) fn answer(&mut self, answer: Unsaved) {
        let Some(Prompt::Unsaved(queue)) = &mut self.prompt else {
            return;
        };
        if queue.is_saving() {
            return;
        }
        let note = queue.asking();
        match answer {
            Unsaved::Cancel => self.prompt = None,
            Unsaved::Discard => {
                self.drop_note(note);
                self.ask_next();
            }
            Unsaved::Save => {
                queue.begin_saving();
                let pending = self.note(note).is_some_and(Note::is_saving);
                if !pending && !self.save_note(note) {
                    self.prompt = None;
                }
            }
        }
    }

    pub(super) fn resolve_prompt(&mut self, note: NoteId, saved: bool) {
        if !matches!(&self.prompt, Some(Prompt::Unsaved(queue)) if queue.awaits_save_of(note)) {
            return;
        }
        match saved {
            true => {
                self.drop_note(note);
                self.ask_next();
            }
            false => self.prompt = None,
        }
    }

    pub(super) fn abandon_prompt(&mut self, note: NoteId) {
        if matches!(&self.prompt, Some(Prompt::Unsaved(queue)) if queue.asking() == note) {
            self.prompt = None;
        }
    }

    fn drop_note(&mut self, note: NoteId) {
        if let Some(index) = self.index(note) {
            drop(self.remove(index));
        }
    }

    fn ask_next(&mut self) {
        let Some(Prompt::Unsaved(queue)) = self.prompt.take() else {
            return;
        };
        match queue.advance(|id| self.note(id).is_some_and(Note::is_modified)) {
            Ok(next) => self.ask(Some(next)),
            Err(Closing::Window) => request_window(WindowRequest::Close),
            Err(Closing::Tab) => self.close_if_empty(),
        }
    }

    fn close_if_empty(&self) {
        if self.notes.is_empty() {
            request_window(WindowRequest::Close);
        }
    }
}
