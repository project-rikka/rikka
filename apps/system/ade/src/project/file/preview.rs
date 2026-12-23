use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rikka_app::prelude::*;
use rikka_file_edit::TextFile;
use rikka_file_kind::{Format, Kind, Media};
use rikka_file_view::{FileView, Prose, Start};
use rikka_ui::search::Search;

use crate::labels;
use crate::project::state::Project;

static TABS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TabId(u64);

impl TabId {
    fn next() -> TabId {
        TabId(TABS.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Face {
    Preview,
    Source,
}

impl Face {
    pub(crate) const ALL: [Face; 2] = [Face::Preview, Face::Source];

    pub(crate) fn at(self) -> usize {
        self as usize
    }

    pub(crate) fn label(self) -> Label {
        match self {
            Face::Preview => tr!("ade.file.preview"),
            Face::Source => tr!("ade.file.source"),
        }
    }

    pub(super) fn first_of(path: &Path) -> Face {
        match Format::from_path(path) {
            Some(format) if format.kind() != Kind::Text || format.is_drawing() => Face::Preview,
            _ => Face::Source,
        }
    }
}

pub(super) struct Opened {
    pub(super) media: Option<Media>,
    pub(super) text: Option<Result<TextFile, Arc<str>>>,
}

impl Opened {
    pub(super) fn read(path: &Path) -> Opened {
        let media = rikka_file_kind::probe(path)
            .ok()
            .flatten()
            .filter(|media| media.bytes > 0);
        let reads_as_text = media.is_none_or(|media| media.textual || media.kind() == Kind::Text);
        Opened {
            media,
            text: reads_as_text
                .then(|| TextFile::read(path).map_err(|error| labels::file_error(&error))),
        }
    }
}

#[derive(Debug)]
pub(crate) enum Look {
    View(Box<FileView>),
    Prose(Prose),
}

#[derive(Debug, PartialEq)]
enum Origin {
    File { path: PathBuf, stamp: u64 },
    Text { revision: u64 },
}

#[derive(Debug)]
pub(crate) struct Preview {
    tab: TabId,
    media: Option<Media>,
    origin: Option<Origin>,
    look: Option<Look>,
}

impl Preview {
    pub(super) fn new() -> Preview {
        Preview {
            tab: TabId::next(),
            media: None,
            origin: None,
            look: None,
        }
    }

    pub(crate) fn tab(&self) -> TabId {
        self.tab
    }

    pub(crate) fn media(&self) -> Option<Media> {
        self.media
    }

    pub(crate) fn look(&self) -> Option<&Look> {
        self.look.as_ref()
    }

    pub(super) fn set_media(&mut self, media: Option<Media>) {
        self.media = media;
        if media.is_some() && !self.draws_file() && !self.draws_text() {
            self.origin = None;
            self.look = None;
        }
    }

    pub(super) fn draws_file(&self) -> bool {
        self.media.is_some_and(|media| media.kind() != Kind::Text)
    }

    pub(super) fn draws_text(&self) -> bool {
        self.media
            .is_some_and(|media| media.format.is_drawing() || media.format.is_markdown())
    }

    pub(super) fn view_mut(&mut self) -> Option<&mut FileView> {
        match &mut self.look {
            Some(Look::View(view)) => Some(view),
            Some(Look::Prose(_)) | None => None,
        }
    }

    pub(super) fn is_playing(&self) -> bool {
        matches!(&self.look, Some(Look::View(view)) if view.is_playing())
    }

    pub(super) fn play_pause(&self) {
        if matches!(self.look, Some(Look::View(_))) {
            self.within(FileView::play_pause);
        }
    }

    pub(super) fn refresh(&mut self, path: &Path, document: &TextDocument) -> bool {
        let Some(media) = self.media else {
            return false;
        };
        let origin = match media.kind() {
            Kind::Text => Origin::Text {
                revision: document.revision(),
            },
            _ => Origin::File {
                path: path.to_owned(),
                stamp: media.stamp,
            },
        };
        if self.origin.as_ref() == Some(&origin) {
            return false;
        }
        self.origin = Some(origin);
        match media.kind() {
            Kind::Text if media.format.is_markdown() => {
                self.look = Some(Look::Prose(Prose::new(document.text())));
            }
            Kind::Text => self.draw(document),
            _ => self.show(path, media),
        }
        true
    }

    fn draw(&mut self, document: &TextDocument) {
        let content: Arc<[u8]> = Arc::from(document.text().into_bytes());
        if self.view_mut().is_some() {
            self.within(move |view| view.redraw(Arc::clone(&content)));
            return;
        }
        self.begin(FileView::drawing(content));
    }

    fn show(&mut self, path: &Path, media: Media) {
        if self.view_mut().is_some() {
            let path = path.to_owned();
            self.within(move |view| view.reload(&path, media));
            return;
        }
        if let Some(view) = FileView::open(path, media, Start::Paused) {
            self.begin(view);
        }
    }

    fn begin(&mut self, view: FileView) {
        self.look = Some(Look::View(Box::new(view)));
        self.within(FileView::start);
    }

    fn within(&self, act: impl Fn(&mut FileView) + 'static) {
        act_keyed(self.tab, Project::file_view, move |view: &mut FileView| {
            act(view);
        });
    }

    pub(super) fn find(&mut self, search: &Search) {
        match &mut self.look {
            Some(Look::Prose(prose)) => prose.refresh(search),
            Some(Look::View(_)) | None => search.close(),
        }
    }
}
