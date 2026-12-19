use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::app::{Breadth, Confirm, Stage, Twitter};
use crate::navigation::Destination;
use crate::{brand, chats, composer, gallery, pages, rail, sidebar, signing};

const BODY: &str = "twitter-desk";

pub(crate) fn body() -> (&'static str, social_kit::ViewId) {
    (BODY, Twitter::here_id())
}

pub(crate) const CENTER_WIDTH: f32 = 600.0;
pub(crate) const SIDEBAR_WIDTH: f32 = 350.0;

const SIGN_IN: usize = 0;
const CONNECTING: usize = 1;
const DESK: usize = 2;

pub(crate) fn framed() -> Element {
    container(component(|twitter: &Twitter| twitter, view))
        .on_chord(Key::Escape, Modifiers::NONE, Twitter::escape)
        .on_chord(Key::Char('n'), Modifiers::CONTROL, Twitter::compose)
        .on_chord(Key::ArrowLeft, Modifiers::ALT, Twitter::back)
        .on_chord(Key::F(5), Modifiers::NONE, Twitter::refresh_top)
        .on_chord(Key::Char('r'), Modifiers::CONTROL, Twitter::refresh_top)
        .fill()
        .any()
}

impl Twitter {
    pub(crate) fn escape(&mut self) {
        if self.composers().is_sheet_open() {
            self.close_composer();
        } else if self.confirm().is_some() {
            self.answer(false);
        } else if self.chats().is_finding() {
            self.here_mut().chats.close_finder();
        } else if self.nav().top() == &crate::navigation::Route::Messages
            && self.chats().open_id().is_some()
        {
            self.close_chat();
        } else {
            self.back();
        }
    }
}

fn view(twitter: &Twitter) -> Element {
    let (rank, name, page) = match twitter.stage() {
        Stage::SignIn => (
            SIGN_IN,
            "sign-in",
            component(|twitter: &Twitter| twitter, signing::view).any(),
        ),
        Stage::Connecting => (
            CONNECTING,
            "connecting",
            component(|twitter: &Twitter| twitter, connecting).any(),
        ),
        Stage::Desk if twitter.is_thread() => (
            DESK,
            "thread",
            component(|twitter: &Twitter| twitter, thread).any(),
        ),
        Stage::Desk => (
            DESK,
            "desk",
            component(|twitter: &Twitter| twitter, desk).any(),
        ),
    };
    page_stack(rank, page.fill())
        .named(name)
        .fill()
        .background(palette().background)
        .any()
}

fn desk(twitter: &Twitter) -> Element {
    let breadth = twitter.breadth();
    let chatting = twitter.nav().top() == &crate::navigation::Route::Messages;
    let center_width = match chatting && breadth != Breadth::Narrow {
        true => CENTER_WIDTH + SIDEBAR_WIDTH,
        false => CENTER_WIDTH,
    };
    let columns = row! {
        spacer().grow(1.0);
        component(|twitter: &Twitter| twitter, rail::view).fill_height();
        component(|twitter: &Twitter| twitter, center).width(center_width).shrink(1.0).fill_height();
        if breadth != Breadth::Narrow && !chatting {
            component(|twitter: &Twitter| twitter, sidebar::view)
                .width(SIDEBAR_WIDTH)
                .fill_height();
        }
        spacer().grow(1.0);
    }
    .fill();
    let layers = vec![
        columns.build().keyed(body()),
        component(|twitter: &Twitter| twitter, overlays).any(),
    ];
    column_of(layers).fill().any()
}

fn thread(_: &Twitter) -> Element {
    let layers = vec![
        component(|twitter: &Twitter| twitter, chats::view)
            .fill()
            .build()
            .keyed(body()),
        component(|twitter: &Twitter| twitter, overlays).any(),
    ];
    column_of(layers).fill().any()
}

pub(crate) fn toast_banner(twitter: &Twitter) -> Option<Element> {
    twitter.toast().map(|toast| {
        banner(toast.message.clone())
            .symbol(MaterialSymbol::INFO)
            .tint(brand::accent())
            .on_dismiss(tr!("twitter.dismiss"), Twitter::dismiss_toast)
            .fill_width()
            .any()
    })
}

fn center(twitter: &Twitter) -> Element {
    container(
        column! {
            collapsible(toast_banner(twitter)).fill_width();
            component(|twitter: &Twitter| twitter, pages::view).grow(1.0).fill_width();
        }
        .fill(),
    )
    .border(1.0, palette().outline)
    .fill()
    .any()
}

fn overlays(twitter: &Twitter) -> Element {
    let mut layers: Vec<Element> = Vec::new();
    if twitter.composers().is_sheet_open() {
        layers.extend(composer::view());
    }
    if twitter.chats().is_finding() {
        layers.extend(chats::finder());
    }
    if let Some(confirm) = twitter.confirm() {
        layers.push(scrim().transition(fade()).any());
        layers.push(confirm_sheet(confirm).centered_on(body()).build());
    }
    if twitter.gallery().viewing().is_some() {
        layers.push(
            component(|twitter: &Twitter| twitter, gallery::lightbox)
                .position(0.0, 0.0)
                .fill()
                .transition(fade())
                .anchored(Anchor::covering(body())),
        );
    }
    column_of(layers).any()
}

fn confirm_sheet(confirm: &Confirm) -> Sheet {
    let (title, message, accept) = match confirm {
        Confirm::Delete(_) => (
            tr!("twitter.confirm.delete-title"),
            tr!("twitter.confirm.delete-body"),
            tr!("twitter.confirm.delete"),
        ),
        Confirm::Block(user) => (
            tr!("twitter.confirm.block-title", handle = user.handle.as_str()),
            tr!("twitter.confirm.block-body"),
            tr!("twitter.confirm.block"),
        ),
        Confirm::Unfollow(user) => (
            tr!(
                "twitter.confirm.unfollow-title",
                handle = user.handle.as_str()
            ),
            tr!("twitter.confirm.unfollow-body"),
            tr!("twitter.confirm.unfollow"),
        ),
    };
    confirm_prompt(
        title,
        message,
        accept,
        |twitter: &mut Twitter, accepted: bool| {
            twitter.answer(accepted);
        },
    )
}

fn connecting(twitter: &Twitter) -> Element {
    let name = twitter
        .saved()
        .iter()
        .find(|saved| Some(saved.key.as_str()) == twitter.current_key())
        .map(|saved| saved.account.handle.clone())
        .unwrap_or_default();
    container(
        column! {
            icon(brand::mark()).extent(Length::px(40.0)).color(palette().text);
            match twitter.error_message() {
                Some(_) => icon(MaterialSymbol::CLOUD_OFF)
                    .extent(Length::px(32.0))
                    .color(palette().danger)
                    .any(),
                None => spinner().any(),
            };
            text(tr!("twitter.connecting", name = name.as_str())).heading().semibold();
            if let Some(error_message) = twitter.error_message() {
                text(error_message.to_owned())
                    .caption()
                    .danger()
                    .align(TextAlign::Center)
                    .fill_width();
            }
            row! {
                if twitter.error_message().is_some() {
                    button(text(tr!("twitter.retry"))).primary().on_press(Twitter::retry);
                }
                button(text(tr!("twitter.accounts.add"))).ghost().on_press(Twitter::sign_in);
            }
            .gap(Space::SNUG);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .width(420.0),
    )
    .center()
    .fill()
    .any()
}

pub(crate) fn destination_symbol(destination: Destination) -> MaterialSymbol {
    match destination {
        Destination::Home => MaterialSymbol::HOME,
        Destination::Explore => MaterialSymbol::SEARCH,
        Destination::Notifications => MaterialSymbol::NOTIFICATIONS,
        Destination::Messages => MaterialSymbol::MAIL,
        Destination::Bookmarks => MaterialSymbol::BOOKMARK,
        Destination::Lists => MaterialSymbol::LIST_ALT,
        Destination::Profile => MaterialSymbol::PERSON,
    }
}

pub(crate) fn destination_label(destination: Destination) -> Label {
    match destination {
        Destination::Home => tr!("twitter.nav.home"),
        Destination::Explore => tr!("twitter.nav.explore"),
        Destination::Notifications => tr!("twitter.nav.notifications"),
        Destination::Messages => tr!("twitter.nav.messages"),
        Destination::Bookmarks => tr!("twitter.nav.bookmarks"),
        Destination::Lists => tr!("twitter.nav.lists"),
        Destination::Profile => tr!("twitter.nav.profile"),
    }
}
