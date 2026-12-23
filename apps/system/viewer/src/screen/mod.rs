mod page;
mod status;

use rikka_app::prelude::*;
use rikka_file_admin::Access;
use rikka_file_kind::Kind;
use rikka_file_view::{FileView, Start};
use rikka_ui::search::Action;

use crate::open_file::OpenFile;
use crate::screen::page::Page;
use crate::screen::status::StatusView;

#[derive(Debug, State)]
pub(crate) enum Screen {
    File(FileView),
    Page(Page),
    Status(StatusView),
}

impl Screen {
    pub(crate) fn open(file: &mut OpenFile) -> Self {
        if let Some(reason) = file.error() {
            return Self::Status(StatusView::cannot_read(reason));
        }
        let Some(media) = file.media() else {
            return Self::Status(StatusView::unsupported());
        };
        if file.access() == Access::Admin && media.kind() != Kind::Text {
            return Self::Status(StatusView::text_only());
        }
        if let Some(view) = FileView::open(file.path(), media, Start::Playing) {
            return Self::File(view);
        }
        let markdown = media.format.is_markdown();
        Self::Page(match file.take_text() {
            Some(text) => Page::elevated(file.path(), markdown, text),
            None => Page::open(file.path(), markdown),
        })
    }

    pub(crate) fn empty() -> Self {
        Self::Status(StatusView::empty())
    }

    pub(crate) fn save(&mut self) {
        if let Some(page) = self.page() {
            page.save();
        }
    }

    pub(crate) fn open_find(&mut self, replacing: bool) {
        if let Some(page) = self.page() {
            page.open_find(replacing);
        }
    }

    pub(crate) fn find(&mut self, action: Action) {
        if let Some(page) = self.page() {
            page.find(action);
        }
    }

    pub(crate) fn stage(&self) -> Element {
        match self {
            Self::File(view) => view.stage(),
            Self::Page(page) => page.stage(),
            Self::Status(status) => status.stage(),
        }
    }

    pub(crate) fn controls(&self) -> Option<Element> {
        match self {
            Self::File(view) => view.controls(),
            Self::Page(_) | Self::Status(_) => None,
        }
    }

    pub(crate) fn detail(&self) -> Option<Element> {
        match self {
            Self::File(view) => view.detail(),
            Self::Page(page) => page.detail(),
            Self::Status(_) => None,
        }
    }

    pub(crate) fn is_finding(&self) -> bool {
        match self {
            Self::Page(page) => page.is_finding(),
            Self::File(_) | Self::Status(_) => false,
        }
    }

    pub(crate) fn unsaved(&self) -> bool {
        match self {
            Self::Page(page) => page.unsaved(),
            Self::File(_) | Self::Status(_) => false,
        }
    }

    fn page(&mut self) -> Option<&mut Page> {
        match self {
            Self::Page(page) => Some(page),
            Self::File(_) | Self::Status(_) => None,
        }
    }
}
