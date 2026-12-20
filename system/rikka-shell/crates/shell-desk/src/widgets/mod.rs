mod about;
mod audio_capture;
mod body;
mod calendar;
mod card;
mod clock;
mod kit;
mod live;
mod media;
mod monitor;
mod needs;
mod note;
mod options;
mod photos;
mod power;
mod quiet;
mod sources;
mod visualizer;
mod weather;

use std::rc::Rc;

pub use about::about;
use desk_layout::visualizer::Backing;
use desk_layout::{Content, Place, Widget};
pub use kit::dial;
pub use live::Live;
pub use options::{Dialog, Restyle, options};
use rikka_types::Size as Extent;
use rikka_ui::{Element, View};
use rikka_widgets::spacer;

use crate::widgets::sources::Sources;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Live,
    Shown,
}

#[must_use]
pub fn widget(widget: &Widget, extent: Extent, live: &Live, mode: Mode) -> Element {
    let sources = Rc::clone(live.sources());
    let widget = widget.clone();
    let backing = match &widget.content {
        Content::Visualizer(visualizer) => visualizer.backing,
        _ => Backing::Card,
    };
    card::card(extent, mode, backing, move || {
        drawn(&widget, &sources, mode)
    })
}

fn drawn(widget: &Widget, sources: &Sources, mode: Mode) -> Element {
    let id = widget.id;
    let size = match (&widget.content, widget.place) {
        (Content::Visualizer(visualizer), _) => return visualizer::view(visualizer, sources, mode),
        (_, Place::Grid { size, .. }) => size,
        (_, Place::Free(_)) => return spacer().build(),
    };
    match &widget.content {
        Content::Clock(clock) => clock::view(clock, size, sources),
        Content::Calendar(calendar) => calendar::view(id, calendar, size, sources),
        Content::Weather(weather) => weather::view(weather, size, sources),
        Content::Media(media) => media::view(media, size, sources),
        Content::Monitor(monitor) => monitor::view(monitor, size, sources),
        Content::Power(power) => power::view(power, size, sources),
        Content::Note(note) => note::view(id, note, size, sources, mode),
        Content::Photos(photos) => photos::view(id, photos, size, sources),
        Content::Visualizer(visualizer) => visualizer::view(visualizer, sources, mode),
    }
}
