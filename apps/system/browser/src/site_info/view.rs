use rikka_app::prelude::*;
use rikka_format::format_bytes;
use rikka_web::Capture;
use rikka_widgets::{column, row};

use crate::permissions::{choice, name, origin_of};
use crate::shell::Shell;
use crate::site_info::{BADGE, Clearing, PEEK_BADGE};
use browser_model::{ProfileKey, Security, TabId};
use browser_pages::Certificate;
use browser_pages::{Internal, Section};

const GLYPH: f32 = 15.0;
const SITE_DATA: &str = "rikka-browser-site-data";
const WIDTH: f32 = 340.0;

pub(crate) fn security_glyph(security: &Security) -> (MaterialSymbol, Color) {
    match security {
        Security::Secure(_) => (MaterialSymbol::LOCK, palette().text_muted),
        Security::Broken { .. } => (MaterialSymbol::WARNING, palette().danger),
        Security::Insecure => (MaterialSymbol::LOCK_OPEN, palette().warning),
        Security::Unknown => (MaterialSymbol::PUBLIC, palette().text_muted),
    }
}

pub(crate) fn badge(symbol: MaterialSymbol, tint: Color, web: bool) -> Element {
    let glyph = icon(symbol).extent(Length::px(GLYPH)).color(tint);
    if !web {
        return container(glyph).build().keyed(BADGE);
    }
    button(glyph)
        .ghost()
        .icon_only()
        .small()
        .focusless()
        .on_press(|shell: &mut Shell| shell.open_site_info())
        .build()
        .keyed(BADGE)
}

pub(crate) fn peek_badge(tab: TabId, security: &Security, size: f32) -> Element {
    let (symbol, tint) = security_glyph(security);
    button(icon(symbol).extent(Length::px(size)).color(tint))
        .ghost()
        .icon_only()
        .small()
        .focusless()
        .on_press(move |shell: &mut Shell| shell.open_site_info_of(tab))
        .build()
        .keyed(PEEK_BADGE)
}

pub(crate) fn capturing(capture: Capture) -> Option<Element> {
    let devices: Vec<MaterialSymbol> = [
        (capture.screen, MaterialSymbol::SCREEN_SHARE),
        (capture.camera, MaterialSymbol::VIDEOCAM),
        (capture.microphone, MaterialSymbol::MIC),
    ]
    .into_iter()
    .filter_map(|(on, symbol)| on.then_some(symbol))
    .collect();
    if devices.is_empty() {
        return None;
    }
    let glyphs = row_of(devices.into_iter().map(|symbol| {
        motion::mark(
            symbol,
            icon(symbol)
                .extent(Length::px(GLYPH))
                .color(palette().danger),
        )
    }))
    .gap(Space::HAIR);
    Some(motion::mark(
        "capturing",
        button(glyphs)
            .ghost()
            .small()
            .focusless()
            .on_press(|shell: &mut Shell| shell.open_site_info()),
    ))
}

pub(crate) fn blocked_popups(blocked: u32) -> Option<Element> {
    (blocked > 0).then(|| {
        motion::mark(
            "blocked-popups",
            button(
                icon(MaterialSymbol::WEB_ASSET_OFF)
                    .extent(Length::px(GLYPH))
                    .color(palette().text_muted),
            )
            .ghost()
            .icon_only()
            .small()
            .focusless()
            .on_press(|shell: &mut Shell| shell.open_site_info()),
        )
    })
}

pub(crate) fn view(shell: &Shell, tab: TabId) -> Element {
    let model = shell.model();
    let Some(tab_entry) = model.tab(tab) else {
        return Element::empty();
    };
    let url = (*tab_entry.meta.url).clone();
    let security = (*tab_entry.meta.security).clone();
    let capture = *tab_entry.meta.capture;
    let zoom = *tab_entry.meta.zoom;
    let popups = *tab_entry.meta.blocked_popups;
    let persistent = tab_entry.profile != ProfileKey::Private;
    drop(model);
    let host = crate::address::display_address(&url).host;
    let clearing = shell.overlays.site.clearing();
    column! {
        text(host).label().semibold().no_wrap();
        connection(&security, shell.overlays.site.certificate_open());
        capture_row(tab, capture).map(|row| motion::unfold("capture", row));
        popups_row(tab, popups).map(|row| motion::unfold("popups", row));
        blocking_row(shell, tab, &url).map(|row| motion::unfold("blocking", row));
        permissions(shell, tab);
        data_row(shell, tab, clearing);
        ((zoom - 1.0).abs() > 0.001).then(|| motion::unfold("zoom", zoom_row(zoom)));
        persistent.then(settings_link);
    }
    .gap(Space::NORMAL)
    .width(WIDTH)
    .any()
}

fn connection(security: &Security, open: bool) -> Element {
    let (symbol, tint, label) = match security {
        Security::Secure(_) => (
            MaterialSymbol::LOCK,
            palette().text_muted,
            tr!("browser.site.secure"),
        ),
        Security::Broken { .. } => (
            MaterialSymbol::WARNING,
            palette().danger,
            tr!("browser.site.broken"),
        ),
        Security::Insecure => (
            MaterialSymbol::LOCK_OPEN,
            palette().warning,
            tr!("browser.site.insecure"),
        ),
        Security::Unknown => (
            MaterialSymbol::INFO,
            palette().text_muted,
            tr!("browser.site.unknown"),
        ),
    };
    let certificate = match security {
        Security::Secure(certificate) | Security::Broken { certificate, .. } => {
            certificate.as_ref()
        }
        Security::Insecure | Security::Unknown => None,
    };
    let problems: Vec<Label> = match security {
        Security::Broken {
            mixed, exception, ..
        } => [
            (*mixed, tr!("browser.site.mixed")),
            (*exception, tr!("browser.site.exception")),
        ]
        .into_iter()
        .filter_map(|(present, label)| present.then_some(label))
        .collect(),
        _ => Vec::new(),
    };
    let toggle = certificate.map(|_| {
        button(
            icon(match open {
                true => MaterialSymbol::EXPAND_LESS,
                false => MaterialSymbol::EXPAND_MORE,
            })
            .extent(Length::px(18.0)),
        )
        .ghost()
        .icon_only()
        .small()
        .focusless()
        .on_press(|shell: &mut Shell| shell.overlays.site.toggle_certificate())
    });
    column! {
        row! {
            icon(symbol).extent(Length::px(18.0)).color(tint);
            text(label).grow(1.0).min_width(0.0);
            toggle;
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
        column_of(
            problems
                .into_iter()
                .map(|problem| text(problem).caption().color(palette().danger).any()),
        )
        .gap(Space::HAIR);
        collapsible(certificate.filter(|_| open).map(details)).fill_width();
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn date(seconds: Option<i64>) -> String {
    seconds
        .and_then(|seconds| jiff::Timestamp::from_second(seconds).ok())
        .map(|at| {
            let date = at.to_zoned_datetime(jiff::tz::TimeZone::system()).date();
            crate::internal::days::day(date, crate::internal::days::today())
        })
        .unwrap_or_default()
}

pub(crate) fn details(certificate: &Certificate) -> Element {
    let line = |label: Label, value: String| {
        row! {
            text(label).caption().muted().width(96.0);
            text(value).caption().grow(1.0).min_width(0.0);
        }
        .gap(Space::SNUG)
        .fill_width()
        .any()
    };
    let pem = certificate.pem.clone();
    column! {
        line(tr!("browser.certificate.subject"), certificate.subject.clone().unwrap_or_default());
        line(tr!("browser.certificate.issuer"), certificate.issuer.clone().unwrap_or_default());
        line(tr!("browser.certificate.valid-from"), date(certificate.valid_from));
        line(tr!("browser.certificate.valid-until"), date(certificate.valid_until));
        row! {
            button(text(tr!("browser.certificate.copy")))
                .secondary()
                .small()
                .focusless()
                .on_press(move || rikka_ui::clipboard::set_text(&pem));
        };
    }
    .gap(Space::TIGHT)
    .padding(Inset::all(Space::SNUG))
    .fill_width()
    .any()
}

fn capture_row(tab: TabId, capture: Capture) -> Option<Element> {
    let label = match (capture.screen, capture.camera, capture.microphone) {
        (true, _, _) => tr!("browser.site.sharing-screen"),
        (false, true, true) => tr!("browser.site.using-camera-microphone"),
        (false, true, false) => tr!("browser.site.using-camera"),
        (false, false, true) => tr!("browser.site.using-microphone"),
        (false, false, false) => return None,
    };
    Some(
        row! {
            text(label).color(palette().danger).grow(1.0).min_width(0.0);
            button(text(tr!("browser.site.stop-capture")))
                .secondary()
                .small()
                .focusless()
                .on_press(move |shell: &mut Shell| {
                    if let Some(view) = shell.view_of(tab) {
                        view.stop_capture();
                    }
                });
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
        .any(),
    )
}

fn popups_row(tab: TabId, blocked: u32) -> Option<Element> {
    if blocked == 0 {
        return None;
    }
    let summary = tr!("browser.site.blocked-popups", count = i64::from(blocked));
    let choice = |label: Label| button(text(label)).secondary().small().focusless();
    Some(
        row! {
            text(summary).grow(1.0).min_width(0.0);
            choice(tr!("browser.site.open-popups"))
                .on_press(move |shell: &mut Shell| shell.open_popups(tab));
            choice(tr!("browser.site.allow-popups"))
                .on_press(move |shell: &mut Shell| shell.allow_popups(tab));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
        .any(),
    )
}

fn blocking_row(shell: &Shell, tab: TabId, url: &str) -> Option<Element> {
    let site = browser_pages::registrable_site(url)?;
    let (key, blocked) = {
        let model = shell.model();
        let tab_entry = model.tab(tab)?;
        (tab_entry.profile, *tab_entry.meta.blocked)
    };
    if !shell.browser().engine_settings(key).block_ads {
        return None;
    }
    let blocks = shell.browser().blocks_on(key, &site);
    let summary = match blocks {
        true => tr!("browser.site.blocked", count = i64::from(blocked)),
        false => tr!("browser.site.unblocked"),
    };
    Some(
        row! {
            column! {
                text(tr!("browser.protection.blocking"));
                motion::roll(
                    summary.as_str().to_owned(),
                    text(summary).caption().muted(),
                );
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            switch(blocks)
                .on_toggle(move |shell: &mut Shell, on: bool| shell.block_on_site(tab, on));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
        .any(),
    )
}

fn permissions(shell: &Shell, tab: TabId) -> Element {
    let rows = shell
        .overlays
        .site
        .permissions()
        .iter()
        .enumerate()
        .map(|(at, permission)| {
            row! {
                text(name(&permission.name)).grow(1.0).min_width(0.0);
                choice(permission.state, move |shell: &mut Shell, state| {
                    shell.permit_site(tab, at, state)
                });
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width()
            .any()
        });
    column! {
        text(tr!("browser.site.permissions")).caption().muted();
        column_of(rows).gap(Space::TIGHT).fill_width();
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn stored(shell: &Shell, tab: TabId) -> Label {
    let view = shell.view_of(tab);
    let Some((view, origin)) = view.and_then(|view| {
        let origin = origin_of(&view.page().uri)?;
        Some((view, origin))
    }) else {
        return tr!("browser.site.data-kept");
    };
    match fetch((SITE_DATA, tab, origin.clone()), move || async move {
        view.site_data(&origin).await
    }) {
        Fetch::Ready(data) if data.cookies == 0 && data.usage == 0 => {
            tr!("browser.site.no-data")
        }
        Fetch::Ready(data) => tr!(
            "browser.site.data-amount",
            cookies = i64::try_from(data.cookies).unwrap_or(i64::MAX),
            size = &format_bytes(data.usage)
        ),
        Fetch::Loading | Fetch::Failed(_) => tr!("browser.site.data-kept"),
    }
}

fn data_row(shell: &Shell, tab: TabId, clearing: Clearing) -> Element {
    let summary = match clearing {
        Clearing::Idle => stored(shell, tab),
        Clearing::Busy => tr!("browser.site.clearing"),
        Clearing::Done => tr!("browser.site.cleared"),
        Clearing::Failed => tr!("browser.site.clearing-failed"),
    };
    column! {
        text(tr!("browser.site.data")).caption().muted();
        row! {
            motion::swap(summary.as_str().to_owned(), text(summary).grow(1.0).min_width(0.0));
            button(text(tr!("browser.site.delete")))
                .secondary()
                .small()
                .focusless()
                .enabled(clearing != Clearing::Busy)
                .on_press(move |shell: &mut Shell| shell.clear_site_data(tab));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn zoom_row(zoom: f64) -> Element {
    row! {
        text(tr!("browser.site.zoom", percent = &format!("{:.0}", zoom * 100.0)))
            .grow(1.0)
            .min_width(0.0);
        button(text(tr!("browser.site.reset")))
            .secondary()
            .small()
            .focusless()
            .on_press(|shell: &mut Shell| shell.zoom(0));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn settings_link() -> Element {
    row! {
        button(text(tr!("browser.site.settings")))
            .ghost()
            .small()
            .focusless()
            .on_press(|shell: &mut Shell| {
                shell.overlays.close_popup();
                shell.open_internal(Internal::Settings(Some(Section::Sites)));
            });
    }
    .any()
}
