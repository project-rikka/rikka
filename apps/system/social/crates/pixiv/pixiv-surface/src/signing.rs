use pixiv_account::Stage;
use rikka_app::prelude::*;
use rikka_web::web_view;
use rikka_widgets::{column, row};

use crate::brand;
use crate::hub::Pixiv;

const WIDTH: f32 = 440.0;

pub(crate) fn view(pixiv: &Pixiv) -> Element {
    let signing = &pixiv.here().signing;
    signing.shown.read();
    match signing.enrollment() {
        Some(enrollment) => portal(pixiv, enrollment.stage(), enrollment.session()),
        None => welcome(pixiv),
    }
}

fn welcome(pixiv: &Pixiv) -> Element {
    let signing = &pixiv.here().signing;
    let error = (*signing.error)
        .clone()
        .or_else(|| pixiv.failure().map(str::to_owned));
    let linked = pixiv.here_linked().is_some();
    let body = column! {
        icon(brand::mark()).extent(Length::px(52.0)).color(brand::accent());
        text(tr!("pixiv.signing.title")).display().bold().align(TextAlign::Center).fill_width();
        text(tr!("pixiv.signing.lead")).label().muted().align(TextAlign::Center).fill_width();
        button(
            row! {
                icon(MaterialSymbol::LOGIN).extent(Length::px(20.0));
                text(tr!("pixiv.signing.start")).label().bold();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center),
        )
        .primary()
        .large()
        .on_press(Pixiv::sign_in)
        .fill_width();
        if let Some(error) = error {
            motion::unfold("error", text(error).caption().danger().align(TextAlign::Center).fill_width());
        }
        if linked || *signing.open {
            button(text(tr!("pixiv.cancel"))).ghost().on_press(Pixiv::leave_sign_in);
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

fn portal(pixiv: &Pixiv, stage: Stage, session: &rikka_web::Session) -> Element {
    let signing = &pixiv.here().signing;
    let (title, lead) = match stage {
        Stage::Pixiv | Stage::Exchanging => (tr!("pixiv.signing.title"), None),
        Stage::Fanbox => (
            tr!("pixiv.signing.fanbox-title"),
            Some(tr!("pixiv.signing.fanbox-lead")),
        ),
    };
    let fanbox = stage == Stage::Fanbox;
    let verifying = *signing.verifying || stage == Stage::Exchanging;
    let error = (*signing.error).clone();
    let mut layers = vec![web_view(session).fill().any()];
    if verifying {
        layers.push(
            container(
                column! {
                    spinner();
                    text(tr!("pixiv.signing.verifying")).label();
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
            .center()
            .background(palette().background.with_alpha(0.85))
            .position(0.0, 0.0)
            .fill()
            .transition(fade())
            .any(),
        );
    }
    column! {
        row! {
            icon(brand::mark()).extent(Length::px(20.0)).color(brand::accent());
            column! {
                text(title).label().semibold().no_wrap();
                if let Some(lead) = lead {
                    text(lead).caption().muted();
                }
            }
            .grow(1.0)
            .min_width(0.0);
            if fanbox {
                button(text(tr!("pixiv.signing.skip"))).ghost().on_press(Pixiv::finish_sign_in);
            } else {
                button(text(tr!("pixiv.cancel"))).ghost().on_press(Pixiv::leave_sign_in);
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::xy(Space::LOOSE, Space::SNUG))
        .fill_width();
        collapsible(error.map(|error| {
            container(text(error).caption().danger())
                .padding(Inset::xy(Space::LOOSE, Space::TIGHT))
                .fill_width()
        }))
        .fill_width();
        column_of(layers).grow(1.0).fill_width();
    }
    .fill()
    .any()
}
