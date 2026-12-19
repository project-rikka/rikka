mod channel;
mod grid;
mod home;
mod library;
mod playlist;
mod results;

use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::feeds::{FeedKey, Listing, Status};
use crate::nav::Place;
use crate::tube::Tube;

pub(crate) fn view(tube: &Tube) -> Element {
    let place = tube.here().nav.current().clone();
    match &place {
        Place::Home => home::view(tube),
        Place::Explore(topic) => home::explore(tube, *topic),
        Place::Shorts => crate::shorts::view(tube),
        Place::Subscriptions => library::subscriptions(tube),
        Place::History => library::history(tube),
        Place::Playlists => library::playlists(tube),
        Place::Downloads => crate::downloads::view(tube),
        Place::Settings => crate::settings::view(tube),
        Place::Search { .. } => results::view(tube, &place),
        Place::Watch { video, playlist } => crate::watch::view(tube, video, playlist.as_ref()),
        Place::Channel { id, tab } => channel::view(tube, id, tab.as_deref()),
        Place::Playlist(id) => playlist::view(tube, id),
    }
}

pub(crate) enum Unready {
    Waiting,
    Failed(String),
}

impl Unready {
    pub(crate) fn view(self) -> Element {
        match self {
            Unready::Waiting => waiting(),
            Unready::Failed(reason) => failed(reason),
        }
    }
}

pub(crate) fn listing<'a>(tube: &'a Tube, key: &FeedKey) -> Result<&'a Listing, Unready> {
    match tube.here().feeds.get(key) {
        Some(listing) => match &listing.status {
            Status::Failed(reason) => Err(Unready::Failed(reason.clone())),
            Status::First => Err(Unready::Waiting),
            Status::Idle | Status::More => Ok(listing),
        },
        None => Err(Unready::Waiting),
    }
}

pub(crate) fn waiting() -> Element {
    motion::swap("waiting", container(spinner()).center().fill())
}

pub(crate) fn failed(reason: String) -> Element {
    motion::swap(
        "failed",
        container(
            column! {
                status_page(MaterialSymbol::CLOUD_OFF, tr!("youtube.page.failed"));
                text(reason).caption().muted().align(TextAlign::Center).max_width(Length::px(520.0));
                button(text(tr!("youtube.page.retry")))
                    .secondary()
                    .on_press(|tube: &mut Tube| tube.refresh());
            }
            .gap(Space::NORMAL)
            .align_items(Align::Center),
        )
        .center()
        .fill(),
    )
}

pub(crate) fn empty(symbol: MaterialSymbol, message: Label) -> Element {
    motion::swap("empty", status_page(symbol, message).fill())
}

pub(crate) fn content_width(tube: &Tube) -> f32 {
    let sidebar = crate::sidebar::width(tube);
    (tube.here().size.width - sidebar - grid::PADDING * 2.0).max(240.0)
}
