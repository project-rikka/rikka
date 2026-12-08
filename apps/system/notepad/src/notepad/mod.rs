mod closing;
mod disk;
mod editing;
mod saving;

use std::io;
use std::path::{Path, PathBuf};

use notepad_preferences::{Preferences, Presentation};
use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse, Filter};
use rikka_file_admin::Access;
use rikka_text_file::TextFile;
use rikka_ui::DragOffer;
use rikka_xdg::RecentFile;

use crate::go_to::GoTo;
use crate::note::{Note, NoteId, Reading};
use crate::recent;
use crate::watching::Watching;

const TEXT: &str = "text/plain";
const EVERYTHING: &str = "*";
const FOLLOW: &str = "rikka.notepad.preferences";

pub(crate) enum Prompt {
    Unsaved(UnsavedQueue<NoteId>),
    GoTo(GoTo),
}

#[derive(State)]
pub(crate) struct Notepad {
    #[untracked]
    watching: Watching,
    #[untracked]
    preferences: Preferences,
    notes: Vec<Note>,
    active: usize,
    presentation: Presentation,
    zoom: u16,
    prompt: Option<Prompt>,
    notice: Option<Label>,
    recent: Vec<RecentFile>,
    folder: Option<PathBuf>,
    queued: Vec<NoteId>,
}

impl Notepad {
    pub(crate) fn opening(sender: Sender<Notepad>, paths: Vec<PathBuf>) -> Notepad {
        let mut notepad = Notepad::empty(sender);
        for path in paths {
            if notepad.position(&path).is_none() {
                notepad.adopt(notepad.notes.len(), Note::opening(path));
            }
        }
        if notepad.notes.is_empty() {
            notepad.adopt(0, Note::blank());
        }
        notepad
    }

    pub(crate) fn holding(sender: Sender<Notepad>, note: Note) -> Notepad {
        let mut notepad = Notepad::empty(sender);
        notepad.adopt(0, note);
        notepad
    }

    fn empty(sender: Sender<Notepad>) -> Notepad {
        let preferences = Preferences::open();
        Notepad {
            watching: Watching::new(sender),
            presentation: preferences.presentation(),
            preferences,
            notes: Vec::new(),
            active: 0,
            zoom: editing::ZOOM_DEFAULT,
            prompt: None,
            notice: None,
            recent: Vec::new(),
            folder: None,
            queued: Vec::new(),
        }
    }

    pub(crate) fn start(&mut self) {
        spawn_blocking(recent::load, |notepad: &mut Notepad, files| {
            notepad.recent = files;
        });
        if let Some(changes) = self.preferences.changes() {
            stream_keyed(FOLLOW, changes, |notepad: &mut Notepad, announcement| {
                notepad.follow_preferences(&announcement);
            });
        }
        let ids: Vec<NoteId> = self.notes.iter().map(Note::id).collect();
        for id in ids {
            self.begin(id);
        }
    }

    pub(crate) fn opened_with(&mut self, open: LaunchRequest) {
        let paths = open.paths();
        match paths.is_empty() {
            true => self.new_note(),
            false => self.open_paths(paths),
        }
    }

    pub(crate) fn window_title(&self) -> Label {
        match self.active_note() {
            Some(note) => tr!("notepad.window-title", name = note.name().as_str()),
            None => tr!("notepad.title"),
        }
    }

    pub(crate) fn notes(&self) -> &[Note] {
        &self.notes
    }

    pub(crate) fn active_index(&self) -> usize {
        self.active
    }

    pub(crate) fn active_note(&self) -> Option<&Note> {
        self.notes.get(self.active)
    }

    fn active_note_mut(&mut self) -> Option<&mut Note> {
        self.notes.get_mut(self.active)
    }

    fn note(&self, id: NoteId) -> Option<&Note> {
        self.notes.iter().find(|note| note.id() == id)
    }

    fn note_mut(&mut self, id: NoteId) -> Option<&mut Note> {
        self.notes.iter_mut().find(|note| note.id() == id)
    }

    fn index(&self, id: NoteId) -> Option<usize> {
        self.notes.iter().position(|note| note.id() == id)
    }

    fn position(&self, path: &Path) -> Option<usize> {
        self.notes.iter().position(|note| note.path() == Some(path))
    }

    pub(crate) fn presentation(&self) -> Presentation {
        self.presentation
    }

    pub(crate) fn prompt(&self) -> Option<&Prompt> {
        self.prompt.as_ref()
    }

    pub(crate) fn notice(&self) -> Option<&Label> {
        self.notice.as_ref()
    }

    pub(crate) fn dismiss_notice(&mut self) {
        self.notice = None;
    }

    pub(crate) fn recent(&self) -> &[RecentFile] {
        &self.recent
    }

    pub(crate) fn select(&mut self, index: usize) {
        if index < self.notes.len() {
            self.active = index;
        }
    }

    fn select_note(&mut self, id: NoteId) {
        if let Some(index) = self.index(id) {
            self.active = index;
        }
    }

    pub(crate) fn step_tab(&mut self, forward: bool) {
        let count = self.notes.len();
        if count < 2 {
            return;
        }
        self.active = match forward {
            true => (self.active + 1) % count,
            false => (self.active + count - 1) % count,
        };
    }

    pub(crate) fn new_note(&mut self) {
        self.adopt(self.notes.len(), Note::blank());
    }

    pub(crate) fn new_window(&mut self) {
        open_window(crate::window::blank());
        skip_view();
    }

    pub(crate) fn take(&mut self, index: usize) -> Option<Note> {
        if self.notes.get(index)?.is_busy() || self.prompt.is_some() {
            return None;
        }
        self.remove(index)
    }

    pub(crate) fn land(&mut self, at: usize, note: Note) {
        let id = note.id();
        self.adopt(at, note);
        self.check_disk(id);
    }

    pub(crate) fn settled(&mut self) {
        if self.notes.is_empty() {
            request_window(WindowRequest::Close);
        }
    }

    fn adopt(&mut self, at: usize, note: Note) {
        if let Some(path) = note.path() {
            self.watching.watch(path);
        }
        let at = at.min(self.notes.len());
        self.notes.insert(at, note);
        self.active = at;
    }

    fn remove(&mut self, index: usize) -> Option<Note> {
        if index >= self.notes.len() {
            return None;
        }
        let note = self.notes.remove(index);
        if let Some(path) = note.path() {
            self.watching.unwatch(path);
        }
        if index < self.active || self.active >= self.notes.len() {
            self.active = self.active.saturating_sub(1);
        }
        Some(note)
    }

    fn begin(&mut self, id: NoteId) {
        match self.note(id) {
            Some(note) if !note.is_ready() => self.load(id, Reading::Open),
            Some(note) if note.path().is_some() => self.check_disk(id),
            Some(_) | None => {}
        }
    }

    pub(crate) fn open_paths(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            if let Some(index) = self.position(&path) {
                self.active = index;
                continue;
            }
            let note = Note::opening(path);
            let id = note.id();
            match self.active_note().is_some_and(Note::is_blank) {
                true => {
                    let at = self.active;
                    self.notes.remove(at);
                    self.adopt(at, note);
                }
                false => self.adopt(self.notes.len(), note),
            }
            self.load(id, Reading::Open);
        }
        self.notice = None;
    }

    pub(crate) fn open_recent(&mut self, path: PathBuf) {
        self.open_paths(vec![path]);
    }

    pub(crate) fn show_open_dialog(&mut self) {
        let chooser = Chooser::open(tr!("notepad.open.title").to_string())
            .parent(window_identifier())
            .accept_label(tr!("notepad.open.accept").to_string())
            .multiple(true)
            .filter(text_filter())
            .filter(everything_filter());
        let chooser = match self.folder() {
            Some(folder) => chooser.current_folder(folder),
            None => chooser,
        };
        spawn_blocking(
            move || chooser.run(),
            |notepad: &mut Notepad, response: rikka_dialog::Result<ChooserResponse>| match response
            {
                Ok(ChooserResponse::Files(paths)) => {
                    notepad.folder = paths
                        .first()
                        .and_then(|path| path.parent())
                        .map(Path::to_path_buf);
                    notepad.open_paths(paths);
                }
                Ok(ChooserResponse::Cancelled) => skip_view(),
                Err(error) => {
                    notepad.notice = Some(tr!("notepad.open.unasked", reason = &error.to_string()));
                }
            },
        );
        skip_view();
    }

    fn folder(&self) -> Option<PathBuf> {
        self.active_note()
            .and_then(Note::path)
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| self.folder.clone())
    }

    pub(crate) fn dropped(offer: DragOffer) {
        spawn_blocking(
            move || {
                offer
                    .uris()
                    .iter()
                    .filter_map(|uri| rikka_open::uri_to_path(uri))
                    .collect::<Vec<PathBuf>>()
            },
            |notepad: &mut Notepad, paths: Vec<PathBuf>| notepad.open_paths(paths),
        );
    }

    fn load(&mut self, id: NoteId, reading: Reading) {
        self.load_as(id, reading, None);
    }

    fn load_as(&mut self, id: NoteId, reading: Reading, access: Option<Access>) {
        let Some(source) = self.note(id).and_then(|note| note.source(access)) else {
            return;
        };
        let access = source.access;
        spawn_blocking(
            move || source.access.read_text(&source.path, source.declared),
            move |notepad: &mut Notepad, read: io::Result<TextFile>| {
                notepad.loaded(id, read, reading, access);
            },
        );
    }

    pub(crate) fn open_as_admin(&mut self, id: NoteId) {
        if let Some(note) = self.note_mut(id) {
            note.begin_loading();
        }
        self.load_as(id, Reading::Open, Some(Access::Admin));
    }

    fn loaded(&mut self, id: NoteId, read: io::Result<TextFile>, reading: Reading, access: Access) {
        let Some(note) = self.note_mut(id) else {
            skip_view();
            return;
        };
        let opened = read.is_ok() && reading == Reading::Open;
        note.read(read, reading, access);
        if opened && let Some(path) = note.path().map(Path::to_path_buf) {
            self.note_recent(path);
        }
    }

    fn note_recent(&mut self, path: PathBuf) {
        spawn_blocking(
            move || recent::note(&path),
            |notepad: &mut Notepad, files| notepad.recent = files,
        );
    }
}

fn text_filter() -> Filter {
    Filter::named(tr!("notepad.filter.text").to_string()).mime_type(TEXT)
}

fn everything_filter() -> Filter {
    Filter::named(tr!("notepad.filter.everything").to_string()).pattern(EVERYTHING)
}
