use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rikka_app::prelude::*;
use rikka_encoding::{Encoding, Unencodable};
use rikka_file_admin::{Access, Admin};
use rikka_text_file::{Format, Stamp, TextFile};
use rikka_ui::LineEnding;
use rikka_ui::search::Search;

const NAME_CHARACTERS: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NoteId(u64);

impl NoteId {
    fn next() -> NoteId {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        NoteId(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Form {
    pub(crate) format: Format,
    pub(crate) line_ending: LineEnding,
}

impl From<&TextFile> for Form {
    fn from(file: &TextFile) -> Form {
        Form {
            format: file.format,
            line_ending: LineEnding::detect(&file.text),
        }
    }
}

pub(crate) enum Phase {
    Loading,
    Ready,
    Denied,
    Failed(Label),
}

#[derive(Clone, Debug)]
pub(crate) enum Notice {
    Damaged,
    ChangedOnDisk,
    RemovedFromDisk,
    Unencodable(Unencodable),
    SaveDenied(PathBuf),
    SaveFailed(String),
}

pub(crate) struct Source {
    pub(crate) path: PathBuf,
    pub(crate) declared: Option<&'static Encoding>,
    pub(crate) access: Access,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    Open,
    Reopen,
    Reload { revision: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Saving {
    Idle,
    Choosing,
    Writing,
}

#[derive(Clone)]
pub(crate) struct Written {
    pub(crate) path: PathBuf,
    pub(crate) form: Form,
    pub(crate) revision: u64,
    pub(crate) access: Access,
}

pub(crate) struct Note {
    id: NoteId,
    document: TextDocument,
    search: Search,
    path: Option<PathBuf>,
    phase: Phase,
    form: Form,
    saved: Form,
    declared: Option<&'static Encoding>,
    stamp: Option<Stamp>,
    missing: bool,
    truncated: bool,
    saving: Saving,
    recheck: bool,
    notice: Option<Notice>,
    access: Access,
}

impl Note {
    pub(crate) fn blank() -> Note {
        Note::new(None, Phase::Ready)
    }

    pub(crate) fn opening(path: PathBuf) -> Note {
        Note::new(Some(path), Phase::Loading)
    }

    fn new(path: Option<PathBuf>, phase: Phase) -> Note {
        Note {
            id: NoteId::next(),
            document: TextDocument::default(),
            search: Search::new(),
            path,
            phase,
            form: Form::default(),
            saved: Form::default(),
            declared: None,
            stamp: None,
            missing: false,
            truncated: false,
            saving: Saving::Idle,
            recheck: false,
            notice: None,
            access: Access::User,
        }
    }

    pub(crate) fn id(&self) -> NoteId {
        self.id
    }

    pub(crate) fn document(&self) -> &TextDocument {
        &self.document
    }

    pub(crate) fn search(&self) -> &Search {
        &self.search
    }

    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub(crate) fn phase(&self) -> &Phase {
        &self.phase
    }

    pub(crate) fn form(&self) -> Form {
        self.form
    }

    pub(crate) fn stamp(&self) -> Option<Stamp> {
        self.stamp
    }

    pub(crate) fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    pub(crate) fn is_elevated(&self) -> bool {
        self.access == Access::Admin
    }

    pub(crate) fn is_ready(&self) -> bool {
        matches!(self.phase, Phase::Ready)
    }

    pub(crate) fn is_busy(&self) -> bool {
        matches!(self.phase, Phase::Loading) || self.is_saving()
    }

    pub(crate) fn is_saving(&self) -> bool {
        self.saving != Saving::Idle
    }

    pub(crate) fn is_writing(&self) -> bool {
        self.saving == Saving::Writing
    }

    pub(crate) fn reload(&self) -> Reading {
        Reading::Reload {
            revision: self.document.revision(),
        }
    }

    pub(crate) fn is_truncated(&self) -> bool {
        self.truncated
    }

    pub(crate) fn is_editable(&self) -> bool {
        self.is_ready() && !self.truncated
    }

    pub(crate) fn is_blank(&self) -> bool {
        self.path.is_none() && self.is_ready() && self.document.is_empty()
    }

    pub(crate) fn is_modified(&self) -> bool {
        if !self.is_ready() {
            return false;
        }
        match self.path {
            None => !self.document.is_empty(),
            Some(_) => self.document.is_modified() || self.form != self.saved || self.missing,
        }
    }

    pub(crate) fn can_reopen(&self) -> bool {
        self.path.is_some() && self.is_ready() && !self.is_modified() && !self.is_saving()
    }

    pub(crate) fn name(&self) -> String {
        if let Some(name) = self.path.as_deref().and_then(Path::file_name) {
            return name.to_string_lossy().into_owned();
        }
        let first = self.document.line_prefix(0, NAME_CHARACTERS + 1);
        let first = first.trim();
        match first.is_empty() {
            true => tr!("notepad.untitled").to_string(),
            false => rikka_format::truncate(first, NAME_CHARACTERS).into_owned(),
        }
    }

    pub(crate) fn title(&self) -> String {
        match self.is_modified() {
            true => format!("• {}", self.name()),
            false => self.name(),
        }
    }

    pub(crate) fn source(&self, access: Option<Access>) -> Option<Source> {
        Some(Source {
            path: self.path.clone()?,
            declared: self.declared,
            access: access.unwrap_or(self.access),
        })
    }

    pub(crate) fn reopen(&mut self, encoding: &'static Encoding) {
        self.declared = Some(encoding);
        self.phase = Phase::Loading;
    }

    pub(crate) fn begin_loading(&mut self) {
        self.phase = Phase::Loading;
    }

    pub(crate) fn read(&mut self, read: io::Result<TextFile>, reading: Reading, access: Access) {
        match (read, reading) {
            (_, Reading::Reload { .. }) if self.is_writing() => self.recheck = true,
            (Ok(file), Reading::Reload { revision }) if self.document.revision() != revision => {
                self.changed_on_disk(file.stamp);
            }
            (Ok(file), Reading::Open | Reading::Reopen) => {
                self.document.reset(&file.text);
                self.adopt(&file, access);
            }
            (Ok(file), Reading::Reload { .. }) => {
                let caret = self.document.caret();
                self.document.set_text(&file.text);
                self.document
                    .place_caret(caret.min(self.document.len()), false);
                self.document.mark_saved();
                self.adopt(&file, access);
            }
            (Err(error), Reading::Open | Reading::Reopen)
                if error.kind() == ErrorKind::NotFound =>
            {
                self.phase = Phase::Ready;
            }
            (Err(error), Reading::Open | Reading::Reopen) if Admin::can_lift(&error) => {
                self.phase = Phase::Denied;
            }
            (Err(error), Reading::Open | Reading::Reopen) => {
                self.phase = Phase::Failed(tr!("notepad.unreadable", reason = &error.to_string()));
            }
            (Err(error), Reading::Reload { .. }) if error.kind() == ErrorKind::NotFound => {
                self.vanished();
            }
            (Err(error), Reading::Reload { .. }) => {
                tracing::warn!(%error, "failed to reload note from disk");
            }
        }
    }

    fn adopt(&mut self, file: &TextFile, access: Access) {
        self.access = access;
        let form = Form::from(file);
        self.form = form;
        self.saved = form;
        self.stamp = Some(file.stamp);
        self.truncated = file.truncated;
        self.missing = false;
        self.notice = file.damaged.then_some(Notice::Damaged);
        self.phase = Phase::Ready;
    }

    pub(crate) fn writing(&mut self) -> Option<(Written, String)> {
        let path = self.path.clone()?;
        Some(self.writing_to(path, None))
    }

    pub(crate) fn choose_path(&mut self) {
        self.saving = Saving::Choosing;
    }

    pub(crate) fn stop_choosing(&mut self) {
        if self.saving == Saving::Choosing {
            self.saving = Saving::Idle;
        }
    }

    pub(crate) fn writing_to(
        &mut self,
        path: PathBuf,
        access: Option<Access>,
    ) -> (Written, String) {
        self.saving = Saving::Writing;
        self.notice = None;
        let text = self
            .form
            .line_ending
            .join(&self.document.text())
            .into_owned();
        let access = access.unwrap_or(match self.path.as_ref() == Some(&path) {
            true => self.access,
            false => Access::User,
        });
        let written = Written {
            path,
            form: self.form,
            revision: self.document.revision(),
            access,
        };
        (written, text)
    }

    pub(crate) fn wrote(
        &mut self,
        written: Written,
        result: rikka_text_file::Result<Stamp>,
    ) -> bool {
        self.saving = Saving::Idle;
        match result {
            Ok(stamp) => {
                if self.document.revision() == written.revision {
                    self.document.mark_saved();
                }
                self.path = Some(written.path);
                self.saved = written.form;
                self.access = written.access;
                self.stamp = Some(stamp);
                self.missing = false;
                true
            }
            Err(rikka_text_file::Error::Unencodable(unencodable)) => {
                self.notice = Some(Notice::Unencodable(unencodable));
                false
            }
            Err(rikka_text_file::Error::Io(error)) if Admin::can_lift(&error) => {
                self.notice = Some(Notice::SaveDenied(written.path));
                false
            }
            Err(rikka_text_file::Error::Io(error)) => {
                self.notice = Some(Notice::SaveFailed(error.to_string()));
                false
            }
        }
    }

    pub(crate) fn take_recheck(&mut self) -> bool {
        std::mem::take(&mut self.recheck)
    }

    pub(crate) fn defer_check(&mut self) {
        self.recheck = true;
    }

    pub(crate) fn changed_on_disk(&mut self, stamp: Stamp) {
        self.stamp = Some(stamp);
        self.missing = false;
        self.notice = Some(Notice::ChangedOnDisk);
    }

    pub(crate) fn vanished(&mut self) {
        self.stamp = None;
        self.missing = true;
        self.notice = Some(Notice::RemovedFromDisk);
    }

    pub(crate) fn dismiss_notice(&mut self) {
        self.notice = None;
    }

    pub(crate) fn set_line_ending(&mut self, line_ending: LineEnding) {
        self.form.line_ending = line_ending;
    }

    pub(crate) fn set_format(&mut self, format: Format) {
        self.form.format = format;
    }
}
