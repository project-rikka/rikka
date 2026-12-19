use rikka_app::prelude::*;
use rikka_barcode::QrCode;
use rikka_web::web_view;
use rikka_widgets::{column, row};

use crate::brand;
use crate::hub::{Bili, Qr};

const WIDTH: f32 = 440.0;
const CODE: f32 = 220.0;
const MODULE: u32 = 8;

pub(crate) fn view(bili: &Bili) -> Element {
    let signing = &bili.here().signing;
    signing.shown.read();
    match &signing.portal {
        Some(portal) => portal_view(bili, portal.session()),
        None => welcome(bili),
    }
}

fn code_picture(url: &str) -> Option<ImageSource> {
    let url = url.to_owned();
    fetch_blocking(("bilibili-qr", url.clone()), move || {
        let code = QrCode::encode(&url).map_err(|error| error.to_string())?;
        let image = code.rasterize(MODULE);
        Ok::<_, String>(ImageSource::Rgba {
            width: image.side(),
            height: image.side(),
            pixels: image.into_rgba().into(),
        })
    })
    .ready()
    .cloned()
}

fn code_area(bili: &Bili) -> Element {
    let signing = &bili.here().signing;
    let frame = |content: Element| {
        container(content)
            .center()
            .background(Color::WHITE)
            .radius(Corner::Panel)
            .size(Length::px(CODE), Length::px(CODE))
            .any()
    };
    if *signing.adopting {
        return frame(spinner().any());
    }
    match &*signing.qr {
        Qr::Fetching => frame(spinner().any()),
        Qr::Showing { url, scanned, .. } => {
            let picture = code_picture(url).map_or_else(
                || spinner().any(),
                |source| image(source).fit(ImageFit::Contain).fill().any(),
            );
            let mut layers = vec![picture];
            if *scanned {
                layers.push(
                    container(
                        column! {
                            icon(MaterialSymbol::CHECK_CIRCLE).extent(Length::px(40.0)).color(brand::accent());
                            text(tr!("bilibili.signing.scanned")).label().semibold().color(Color::BLACK).align(TextAlign::Center);
                        }
                        .gap(Space::SNUG)
                        .align_items(Align::Center),
                    )
                    .center()
                    .background(Color::WHITE.with_alpha(0.92))
                    .position(0.0, 0.0)
                    .fill()
                    .transition(fade())
                    .any(),
                );
            }
            frame(column_of(layers).fill().any())
        }
        Qr::Expired => frame(
            column! {
                text(tr!("bilibili.signing.expired")).label().color(Color::BLACK);
                button(text(tr!("bilibili.signing.refresh"))).primary().on_press(Bili::fetch_qr);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .any(),
        ),
        Qr::Failed(reason) => frame(
            column! {
                text(reason.clone()).caption().danger().align(TextAlign::Center);
                button(text(tr!("bilibili.retry"))).primary().on_press(Bili::fetch_qr);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .padding(Inset::all(Space::NORMAL))
            .any(),
        ),
    }
}

fn welcome(bili: &Bili) -> Element {
    let error = (*bili.here().signing.error).clone();
    let body = column! {
        icon(brand::mark()).extent(Length::px(52.0)).color(brand::accent());
        text(tr!("bilibili.signing.title")).display().bold().align(TextAlign::Center).fill_width();
        text(tr!("bilibili.signing.scan")).label().muted().align(TextAlign::Center).fill_width();
        code_area(bili);
        if let Some(error) = error {
            motion::unfold("error", text(error).caption().danger().align(TextAlign::Center).fill_width());
        }
        button(
            row! {
                icon(MaterialSymbol::LANGUAGE).extent(Length::px(20.0));
                text(tr!("bilibili.signing.browser")).label();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center),
        )
        .secondary()
        .on_press(Bili::sign_in_web)
        .fill_width();
        button(text(tr!("bilibili.cancel"))).ghost().on_press(Bili::leave_sign_in);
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

fn portal_view(bili: &Bili, session: &rikka_web::Session) -> Element {
    let adopting = *bili.here().signing.adopting;
    let mut layers = vec![web_view(session).fill().any()];
    if adopting {
        layers.push(
            container(
                column! {
                    spinner();
                    text(tr!("bilibili.signing.verifying")).label();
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
            text(tr!("bilibili.signing.title")).label().semibold().no_wrap().grow(1.0);
            button(text(tr!("bilibili.signing.use-code"))).ghost().on_press(Bili::leave_web);
            button(text(tr!("bilibili.cancel"))).ghost().on_press(Bili::leave_sign_in);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::xy(Space::LOOSE, Space::SNUG))
        .fill_width();
        column_of(layers).grow(1.0).fill_width();
    }
    .fill()
    .any()
}
