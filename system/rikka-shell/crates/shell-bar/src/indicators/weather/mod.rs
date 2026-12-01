mod mark;
mod panel;

use futures_util::StreamExt;
use futures_util::stream::{self, BoxStream};
use rikka_ui::{Axis, Element};
use shell_feeds::Feeds;

use crate::indicators::{Indicator, Kind, Shelf};

pub(crate) struct Outlook {
    feeds: Feeds,
}

impl Outlook {
    #[must_use]
    pub(crate) fn new(feeds: Feeds) -> Outlook {
        Outlook { feeds }
    }
}

impl Indicator for Outlook {
    fn kind(&self) -> Kind {
        Kind::Weather
    }

    fn changes(&self) -> BoxStream<'static, ()> {
        stream::select(
            self.feeds.services.weather().changes().map(|_| ()),
            self.feeds.scale.changes().map(|_| ()),
        )
        .boxed()
    }

    fn mark(&self, axis: Axis) -> Option<Element> {
        let state = self.feeds.services.weather().state();
        let report = state.report.as_ref()?;
        Some(mark::view(&report.now, self.feeds.scale.get(), axis))
    }

    fn panel(&self, _shelf: &Shelf) -> Element {
        panel::view(&self.feeds)
    }
}

impl std::fmt::Debug for Outlook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Outlook").finish_non_exhaustive()
    }
}
