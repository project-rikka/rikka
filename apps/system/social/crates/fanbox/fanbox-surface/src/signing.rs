use pixiv_account::Stage;
use rikka_app::prelude::*;
use rikka_web::web_view;
use rikka_widgets::{column, row};

use crate::brand;
use crate::desk::bond_failure;
use crate::hub::Fanbox;

const WIDTH: f32 = 440.0;

pub(crate) fn view(fanbox: &Fanbox) -> Element {
    let signing = &fanbox.here().signing;
    signing.shown.read();
    match signing.enrollment() {
        Some(enrollment) => portal(fanbox, enrollment.stage(), enrollment.session()),
        None => card(
            fanbox,
            tr!("fanbox.signing.title"),
            tr!("fanbox.signing.lead"),
            tr!("fanbox.signing.start"),
            (*signing.error).clone(),
        ),
    }
}

pub(crate) fn connect(fanbox: &Fanbox) -> Element {
    let failure = fanbox
        .current_key()
        .and_then(|key| fanbox.linked(key))
        .and_then(|linked| bond_failure(&linked.bond));
    let name = fanbox
        .current_key()
        .map(|key| fanbox.account_name(key))
        .unwrap_or_default();
    card(
        fanbox,
        tr!("fanbox.connect.title"),
        tr!("fanbox.connect.lead", name = name.as_str()),
        tr!("fanbox.connect.start"),
        failure,
    )
}

fn card(
    fanbox: &Fanbox,
    title: Label,
    lead: Label,
    start: Label,
    error: Option<String>,
) -> Element {
    let checkable = fanbox.current_key().is_some();
    let open = *fanbox.here().signing.open;
    let body = column! {
        icon(brand::mark()).extent(Length::px(52.0)).color(brand::accent());
        text(title).display().bold().align(TextAlign::Center).fill_width();
        text(lead).label().muted().align(TextAlign::Center).fill_width();
        button(
            row! {
                icon(MaterialSymbol::LOGIN).extent(Length::px(20.0));
                text(start).label().bold();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center),
        )
        .primary()
        .large()
        .on_press(Fanbox::connect)
        .fill_width();
        if checkable && !open {
            button(text(tr!("fanbox.connect.check"))).ghost().on_press(Fanbox::recheck);
        }
        if let Some(error) = error {
            motion::unfold("error", text(error).caption().danger().align(TextAlign::Center).fill_width());
        }
        if open {
            button(text(tr!("fanbox.cancel"))).ghost().on_press(Fanbox::leave_sign_in);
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

fn portal(fanbox: &Fanbox, stage: Stage, session: &rikka_web::Session) -> Element {
    let signing = &fanbox.here().signing;
    let title = match stage {
        Stage::Pixiv | Stage::Exchanging => tr!("fanbox.signing.pixiv"),
        Stage::Fanbox => tr!("fanbox.signing.title"),
    };
    let verifying = *signing.verifying || stage == Stage::Exchanging;
    let error = (*signing.error).clone();
    let mut layers = vec![web_view(session).fill().any()];
    if verifying {
        layers.push(
            container(
                column! {
                    spinner();
                    text(tr!("fanbox.signing.verifying")).label();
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
            text(title).label().semibold().no_wrap().grow(1.0);
            button(text(tr!("fanbox.cancel"))).ghost().on_press(Fanbox::leave_sign_in);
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
