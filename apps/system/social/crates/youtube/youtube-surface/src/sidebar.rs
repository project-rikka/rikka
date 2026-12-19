use rikka_app::prelude::*;
use rikka_ui::hash_of;
use rikka_widgets::{column, row};
use youtube_api::{ChannelId, PlaylistId, Thumbnails};

use crate::cards::lit;
use crate::feeds::Topic;
use crate::nav::Place;
use crate::pictures::round;
use crate::tube::Tube;

const FULL: f32 = 240.0;
const MINI: f32 = 76.0;
const LINE: f32 = 40.0;
const MINI_LINE: f32 = 56.0;
const NARROW: f32 = 1100.0;
const WATCH_LATER: &str = "WL";
const LIKED: &str = "LL";

#[derive(Clone)]
enum Line {
    Destination(MaterialSymbol, Label, Place),
    Heading(Label),
    Channel(ChannelId, String, Thumbnails, bool),
    SignIn,
    Rule(Section),
}

#[derive(Clone, Copy, Hash)]
enum Section {
    Main,
    You,
    Subscriptions,
    Explore,
}

impl Line {
    fn name(&self) -> u64 {
        match self {
            Line::Destination(_, _, place) => hash_of(("destination", place)),
            Line::Heading(label) => hash_of(("heading", label.to_string())),
            Line::Channel(id, ..) => hash_of(("channel", id)),
            Line::SignIn => hash_of("sign-in"),
            Line::Rule(section) => hash_of(("rule", section)),
        }
    }
}

pub(crate) fn width(tube: &Tube) -> f32 {
    match (shown(tube), is_full(tube)) {
        (false, _) => 0.0,
        (true, true) => FULL,
        (true, false) => MINI,
    }
}

fn shown(tube: &Tube) -> bool {
    !tube.here().nav.current().is_watch()
}

fn is_wide(tube: &Tube) -> bool {
    tube.here().size.width >= NARROW
}

fn is_full(tube: &Tube) -> bool {
    tube.here().sidebar_open && is_wide(tube)
}

impl Tube {
    pub(crate) fn toggle_menu(&mut self) {
        match shown(self) && is_wide(self) {
            true => {
                motion::reshape();
                self.here_mut().sidebar_open = !self.here_mut().sidebar_open;
            }
            false => self.here_mut().drawer_open = !self.here_mut().drawer_open,
        }
    }

    fn close_drawer(&mut self) {
        self.here_mut().drawer_open = false;
    }
}

pub(crate) fn drawer(tube: &Tube) -> Vec<Element> {
    if !tube.here().drawer_open {
        return Vec::new();
    }
    vec![
        scrim()
            .on_dismiss(|tube: &mut Tube| tube.close_drawer())
            .transition(motion::fade())
            .keyed("youtube-drawer-scrim")
            .any(),
        container(full(tube))
            .background(palette().surface)
            .pane()
            .height(tube.here().size.height - crate::desk::CAPTION)
            .on_chord(Key::Escape, Modifiers::NONE, |tube: &mut Tube| {
                tube.close_drawer()
            })
            .position(0.0, 0.0)
            .transition(motion::slide(Edge::Leading))
            .keyed("youtube-drawer")
            .any(),
    ]
}

pub(crate) fn view(tube: &Tube) -> Option<Element> {
    if !shown(tube) {
        return None;
    }
    Some(match is_full(tube) {
        true => full(tube),
        false => mini(tube),
    })
}

fn main_lines() -> Vec<Line> {
    vec![
        Line::Destination(MaterialSymbol::HOME, tr!("youtube.nav.home"), Place::Home),
        Line::Destination(
            MaterialSymbol::SMART_DISPLAY,
            tr!("youtube.nav.shorts"),
            Place::Shorts,
        ),
        Line::Destination(
            MaterialSymbol::SUBSCRIPTIONS,
            tr!("youtube.nav.subscriptions"),
            Place::Subscriptions,
        ),
    ]
}

fn full(tube: &Tube) -> Element {
    let mut lines = main_lines();
    lines.push(Line::Rule(Section::Main));
    lines.push(Line::Heading(tr!("youtube.nav.you")));
    lines.push(Line::Destination(
        MaterialSymbol::HISTORY,
        tr!("youtube.nav.history"),
        Place::History,
    ));
    if tube.is_signed_in() {
        lines.push(Line::Destination(
            MaterialSymbol::PLAYLIST_PLAY,
            tr!("youtube.nav.playlists"),
            Place::Playlists,
        ));
        lines.push(Line::Destination(
            MaterialSymbol::WATCH_LATER,
            tr!("youtube.nav.watch-later"),
            Place::Playlist(PlaylistId::new(WATCH_LATER)),
        ));
        lines.push(Line::Destination(
            MaterialSymbol::THUMB_UP,
            tr!("youtube.nav.liked"),
            Place::Playlist(PlaylistId::new(LIKED)),
        ));
    }
    lines.push(Line::Destination(
        MaterialSymbol::DOWNLOAD,
        tr!("youtube.nav.downloads"),
        Place::Downloads,
    ));
    lines.push(Line::Rule(Section::You));
    if tube.is_signed_in() {
        if !tube.subscriptions().is_empty() {
            lines.push(Line::Heading(tr!("youtube.nav.subscriptions")));
            lines.extend(tube.subscriptions().iter().filter_map(|subscription| {
                let channel = &subscription.channel;
                Some(Line::Channel(
                    channel.id.clone()?,
                    channel.name.clone(),
                    channel.avatar.clone(),
                    subscription.fresh,
                ))
            }));
            lines.push(Line::Rule(Section::Subscriptions));
        }
    } else {
        lines.push(Line::SignIn);
        lines.push(Line::Rule(Section::Subscriptions));
    }
    lines.push(Line::Heading(tr!("youtube.nav.explore")));
    lines.extend(
        Topic::ALL
            .into_iter()
            .map(|topic| Line::Destination(topic.symbol(), topic.label(), Place::Explore(topic))),
    );
    lines.push(Line::Rule(Section::Explore));
    lines.push(Line::Destination(
        MaterialSymbol::SETTINGS,
        tr!("youtube.nav.settings"),
        Place::Settings,
    ));
    let current = tube.here().nav.current().clone();
    let origin = tube.here().nav.origin().clone();
    let selected = lines
        .iter()
        .position(|line| matches!(line, Line::Destination(_, _, place) if *place == current))
        .or_else(|| {
            lines
                .iter()
                .position(|line| matches!(line, Line::Destination(_, _, place) if *place == origin))
        });
    let names: Vec<u64> = lines.iter().map(Line::name).collect();
    let reachable: Vec<bool> = lines
        .iter()
        .map(|line| matches!(line, Line::Destination(..) | Line::Channel(..)))
        .collect();
    lazy_column(lines.len(), move |slot| match &lines[slot.index] {
        Line::Destination(symbol, label, place) => {
            destination(*symbol, label.clone(), place.clone(), slot.selected)
        }
        Line::Heading(label) => container(text(label.clone()).label().bold())
            .padding(Inset::edges(
                Space::SNUG,
                Space::NORMAL,
                Space::TIGHT,
                Space::NORMAL,
            ))
            .fill_width()
            .any(),
        Line::Channel(id, name, avatar, fresh) => channel(id, name, avatar, *fresh),
        Line::SignIn => sign_in(),
        Line::Rule(_) => container(rule())
            .padding(Inset::xy(Space::NONE, Space::SNUG))
            .fill_width()
            .any(),
    })
    .estimate(LINE)
    .padding(Inset::xy(Space::SNUG, Space::SNUG))
    .place(&tube.here().guide_place)
    .selected(selected)
    .lit(true)
    .named(move |at| names[at])
    .reachable(move |at| reachable[at])
    .width(FULL)
    .fill_height()
    .any()
}

fn destination(symbol: MaterialSymbol, label: Label, place: Place, selected: bool) -> Element {
    container(
        row! {
            lit(icon(symbol).extent(Length::px(22.0)), selected);
            text(label).label().no_wrap().grow(1.0).min_width(0.0);
        }
        .gap(Space::LOOSE)
        .align_items(Align::Center)
        .fill_width(),
    )
    .padding(Inset::xy(Space::NORMAL, Space::NONE))
    .height(LINE)
    .radius(Corner::Item)
    .on_press(move |tube: &mut Tube| tube.root(place.clone()))
    .fill_width()
    .any()
}

fn channel(id: &ChannelId, name: &str, avatar: &Thumbnails, fresh: bool) -> Element {
    let place = Place::Channel {
        id: id.clone(),
        tab: None,
    };
    container(
        row! {
            round(avatar, name, 24.0);
            text(name.to_owned()).label().no_wrap().grow(1.0).min_width(0.0);
            if fresh {
                container(spacer()).size(Length::px(6.0), Length::px(6.0)).radius(3.0).background(palette().accent);
            }
        }
        .gap(Space::LOOSE)
        .align_items(Align::Center)
        .fill_width(),
    )
    .padding(Inset::xy(Space::NORMAL, Space::NONE))
    .height(LINE)
    .radius(Corner::Item)
    .on_press(move |tube: &mut Tube| tube.go(place.clone()))
    .fill_width()
    .any()
}

fn sign_in() -> Element {
    column! {
        text(tr!("youtube.nav.sign-in-hint")).caption().muted();
        button(row! {
            icon(MaterialSymbol::ACCOUNT_CIRCLE).extent(Length::px(20.0));
            text(tr!("youtube.account.sign-in")).label().semibold();
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center))
        .secondary()
        .on_press(|tube: &mut Tube| tube.sign_in());
    }
    .gap(Space::SNUG)
    .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
    .fill_width()
    .any()
}

fn mini(tube: &Tube) -> Element {
    let current = tube.here().nav.origin().clone();
    let mut lines = main_lines();
    lines.push(Line::Destination(
        MaterialSymbol::HISTORY,
        tr!("youtube.nav.history"),
        Place::History,
    ));
    lines.push(Line::Destination(
        MaterialSymbol::DOWNLOAD,
        tr!("youtube.nav.downloads"),
        Place::Downloads,
    ));
    let destinations: Vec<(MaterialSymbol, Label, Place)> = lines
        .into_iter()
        .filter_map(|line| match line {
            Line::Destination(symbol, label, place) => Some((symbol, label, place)),
            _ => None,
        })
        .collect();
    let selected = destinations
        .iter()
        .position(|(_, _, place)| *place == current);
    lazy_column(destinations.len(), move |slot| {
        let (symbol, label, place) = destinations[slot.index].clone();
        mini_destination(symbol, label, place, slot.selected)
    })
    .uniform(Length::px(MINI_LINE))
    .gap(Space::HAIR)
    .padding(Inset::xy(Space::TIGHT, Space::SNUG))
    .selected(selected)
    .lit(true)
    .width(MINI)
    .fill_height()
    .any()
}

fn mini_destination(symbol: MaterialSymbol, label: Label, place: Place, selected: bool) -> Element {
    container(
        column! {
            lit(icon(symbol).extent(Length::px(22.0)), selected);
            text(label).text_size(10.0).no_wrap();
        }
        .gap(Space::HAIR)
        .align_items(Align::Center),
    )
    .center()
    .radius(Corner::Item)
    .on_press(move |tube: &mut Tube| tube.root(place.clone()))
    .size(Length::FILL, Length::px(MINI_LINE))
    .any()
}
