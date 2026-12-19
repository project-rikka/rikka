use rikka_app::prelude::*;
use rikka_web::web_view;
use rikka_widgets::{column, row};

use super::Step;
use crate::app::Twitter;
use crate::brand;

const WIDTH: f32 = 440.0;

pub(crate) fn view(twitter: &Twitter) -> Element {
    let signing = twitter.signing();
    match (signing.step(), signing.session()) {
        (Step::Page, Some(page)) => portal(twitter, page),
        _ => centered(twitter),
    }
}

fn centered(twitter: &Twitter) -> Element {
    let signing = twitter.signing();
    let error_message = signing.error_message().or_else(|| twitter.error_message());
    let progress = match signing.step() {
        Step::Verifying => motion::swap(
            "verifying",
            column! {
                spinner();
                text(tr!("twitter.signing.verifying")).label().muted();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .padding(Inset::xy(Space::NONE, Space::LOOSE))
            .fill_width(),
        ),
        _ => motion::swap(
            "welcome",
            column! {
                text(tr!("twitter.signing.lead")).label().muted().align(TextAlign::Center).fill_width();
                button(
                    row! {
                        icon(MaterialSymbol::LANGUAGE).extent(Length::px(20.0));
                        text(tr!("twitter.signing.browser")).label().bold();
                    }
                    .gap(Space::SNUG)
                    .align_items(Align::Center),
                )
                .primary()
                .large()
                .on_press(Twitter::sign_in)
                .fill_width();
            }
            .gap(Space::NORMAL)
            .fill_width(),
        ),
    };
    let body = column! {
        icon(brand::mark()).extent(Length::px(48.0)).color(palette().text);
        text(tr!("twitter.signing.headline")).display().bold().align(TextAlign::Center).fill_width();
        text(tr!("twitter.signing.title")).title().bold();
        progress;
        if let Some(error_message) = error_message {
            motion::unfold(
                "error",
                text(error_message.to_owned()).caption().danger().align(TextAlign::Center).fill_width(),
            );
        }
        if twitter.has_desk() {
            button(text(tr!("twitter.cancel"))).ghost().on_press(Twitter::leave_sign_in);
        }
    }
    .gap(Space::LOOSE)
    .align_items(Align::Center)
    .fill_width();
    container(
        container(body)
            .padding(Inset::all(Space::WIDE))
            .background(palette().surface)
            .radius(Corner::Panel)
            .width(WIDTH),
    )
    .center()
    .fill()
    .any()
}

fn portal(twitter: &Twitter, page: &rikka_web::Session) -> Element {
    column! {
        row! {
            icon(brand::mark()).extent(Length::px(20.0)).color(palette().text);
            text(tr!("twitter.signing.title")).label().semibold().no_wrap();
            spacer().grow(1.0);
            if twitter.has_desk() || twitter.signing().is_open() {
                button(text(tr!("twitter.cancel"))).ghost().on_press(Twitter::leave_sign_in);
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::xy(Space::LOOSE, Space::SNUG))
        .fill_width();
        web_view(page).grow(1.0).fill_width();
    }
    .fill()
    .any()
}
