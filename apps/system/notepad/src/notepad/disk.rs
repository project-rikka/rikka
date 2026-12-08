use std::io;
use std::path::Path;
use std::time::Duration;

use rikka_app::prelude::*;
use rikka_text_file::Stamp;

use super::Notepad;
use crate::note::{Note, NoteId};

const DISK_SETTLE: Duration = Duration::from_millis(150);

impl Notepad {
    pub(crate) fn disk_touched(&mut self, touched: Option<&Path>) {
        let notes: Vec<NoteId> = self
            .notes
            .iter()
            .filter(|note| {
                note.path()
                    .is_some_and(|path| touched.is_none_or(|touched| touched == path))
            })
            .map(Note::id)
            .collect();
        for id in notes {
            after_keyed(
                ("notepad-disk", id),
                DISK_SETTLE,
                move |notepad: &mut Notepad| {
                    notepad.check_disk(id);
                },
            );
        }
        skip_view();
    }

    pub(super) fn check_disk(&mut self, id: NoteId) {
        let Some(path) = self.note(id).and_then(Note::path).map(Path::to_path_buf) else {
            skip_view();
            return;
        };
        let reading = path.clone();
        spawn_blocking_keyed(
            ("notepad-stamp", id),
            move || Stamp::read(&reading),
            move |notepad: &mut Notepad, stamp: io::Result<Option<Stamp>>| {
                notepad.compare_disk(id, &path, stamp);
            },
        );
        skip_view();
    }

    fn compare_disk(&mut self, id: NoteId, path: &Path, stamp: io::Result<Option<Stamp>>) {
        let Some(note) = self
            .note_mut(id)
            .filter(|note| note.path() == Some(path) && note.is_ready())
        else {
            skip_view();
            return;
        };
        if note.is_writing() {
            note.defer_check();
            skip_view();
            return;
        }
        match stamp {
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "failed to inspect note on disk");
                skip_view();
            }
            Ok(stamp) if stamp == note.stamp() => skip_view(),
            Ok(None) => note.vanished(),
            Ok(Some(_)) if !note.is_modified() && !note.is_elevated() => {
                let reload = note.reload();
                self.load(id, reload);
            }
            Ok(Some(stamp)) => note.changed_on_disk(stamp),
        }
    }

    pub(crate) fn reload_from_disk(&mut self, id: NoteId) {
        if let Some(reload) = self.note(id).map(Note::reload) {
            self.load(id, reload);
        }
    }

    pub(crate) fn dismiss_note_notice(&mut self, id: NoteId) {
        if let Some(note) = self.note_mut(id) {
            note.dismiss_notice();
        }
    }
}
