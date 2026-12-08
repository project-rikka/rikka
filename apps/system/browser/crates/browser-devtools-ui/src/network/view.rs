use std::sync::Arc;

use base64::Engine;
use browser_devtools::{Header, Headers, Request, RequestCookie};
use rikka_app::prelude::*;
use rikka_format::format_bytes;
use rikka_ui::hash_of;
use serde_json::Value;

use crate::network::{Column, Detail, Details, Kind, NetworkPanel, Throttling};
use crate::preferences::Preferences;
use crate::toolbox::Toolbox;
use crate::widgets::table::{self, Column as TableColumn};
use crate::widgets::{
    ROW, chip, code, duration, empty, glyph, heading, host_of, short_url, sidebar_tabs, toggle,
};

fn columns() -> Vec<TableColumn> {
    vec![
        TableColumn::new(tr!("devtools.network.status"), 0.06),
        TableColumn::new(tr!("devtools.network.method"), 0.06),
        TableColumn::new(tr!("devtools.network.domain"), 0.13),
        TableColumn::new(tr!("devtools.network.file"), 0.22),
        TableColumn::new(tr!("devtools.network.initiator"), 0.09),
        TableColumn::new(tr!("devtools.network.type"), 0.07),
        TableColumn::new(tr!("devtools.network.transferred"), 0.09).end(),
        TableColumn::new(tr!("devtools.network.size"), 0.08).end(),
        TableColumn::new(tr!("devtools.network.timeline"), 0.20),
    ]
}

pub(crate) fn view(panel: &NetworkPanel, preferences: &Preferences) -> Element {
    let list = column_of([
        toolbar(panel, preferences),
        rule().any(),
        component(|panel: &NetworkPanel| panel, request_list).fill(),
        component(|panel: &NetworkPanel| panel, summary),
    ])
    .fill()
    .any();
    match panel.selected.is_some() {
        true => split(
            Axis::Horizontal,
            *panel.detail_ratio,
            list,
            component(|panel: &NetworkPanel| panel, details),
        )
        .on_resize(|toolbox: &mut Toolbox, ratio: f32| toolbox.network.detail_ratio.set(ratio))
        .fill()
        .any(),
        false => list,
    }
}

fn toolbar(panel: &NetworkPanel, preferences: &Preferences) -> Element {
    let kind = *panel.kind;
    let persist = preferences.persist_logs;
    let disabled = preferences.disable_cache;
    let throttling = *panel.throttling;
    let blocking = *panel.blocking;
    let mut items = vec![
        glyph(MaterialSymbol::DELETE_SWEEP)
            .on_press(|toolbox: &mut Toolbox| toolbox.network.clear())
            .tooltip(tr!("devtools.network.clear")),
        search_field(&panel.filter)
            .placeholder(tr!("devtools.network.filter"))
            .control_size(ControlSize::Small)
            .on_change(|toolbox: &mut Toolbox| toolbox.network.filter_changed())
            .width(200.0)
            .any(),
    ];
    for candidate in Kind::ALL {
        items.push(
            chip(candidate.label(), candidate == kind)
                .on_press(move |toolbox: &mut Toolbox| toolbox.network.set_kind(candidate))
                .any(),
        );
    }
    items.extend([
        spacer().grow(1.0).any(),
        row_of([
            checkbox(persist)
                .on_toggle(|toolbox: &mut Toolbox, on: bool| toolbox.set_persist_logs(on))
                .any(),
            text(tr!("devtools.network.persist"))
                .caption()
                .no_wrap()
                .any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .any(),
        row_of([
            checkbox(disabled)
                .on_toggle(|toolbox: &mut Toolbox, on: bool| toolbox.set_cache_disabled(on))
                .any(),
            text(tr!("devtools.network.disable-cache"))
                .caption()
                .no_wrap()
                .any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .any(),
        combo(
            Throttling::ALL
                .iter()
                .position(|candidate| *candidate == throttling),
        )
        .options(Throttling::ALL.map(Throttling::label))
        .control_size(ControlSize::Small)
        .on_select(|toolbox: &mut Toolbox, index: usize| {
            if let (Some(live), Some(throttling)) =
                (toolbox.live().cloned(), Throttling::ALL.get(index))
            {
                toolbox.network.set_throttling(&live, *throttling);
            }
        })
        .width(150.0)
        .any(),
        toggle(MaterialSymbol::BLOCK, blocking)
            .on_press(|toolbox: &mut Toolbox| {
                let shown = !*toolbox.network.blocking;
                toolbox.network.blocking.set(shown);
            })
            .tooltip(tr!("devtools.network.blocking")),
    ]);
    let bar = crate::widgets::bar(items);
    let blocking_panel = blocking.then(|| motion::unfold("blocking", blocking_view(panel)));
    column_of(std::iter::once(bar).chain(blocking_panel))
        .fill_width()
        .any()
}

fn blocking_view(panel: &NetworkPanel) -> Element {
    let rows = panel.blocked.iter().map(|url| {
        let removed = url.clone();
        row_of([
            code(url.clone()).grow(1.0).any(),
            glyph(MaterialSymbol::CLOSE)
                .on_press(move |toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.network.unblock(&live, &removed);
                    }
                })
                .tooltip(tr!("devtools.network.unblock")),
        ])
        .align_items(Align::Center)
        .any()
    });
    container(
        column_of(
            std::iter::once(
                text_field(&panel.block_input)
                    .placeholder(tr!("devtools.network.block-placeholder"))
                    .control_size(ControlSize::Small)
                    .on_submit(|toolbox: &mut Toolbox| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.network.add_block_from_input(&live);
                        }
                    })
                    .fill_width()
                    .any(),
            )
            .chain(rows),
        )
        .gap(Space::TIGHT),
    )
    .padding(Space::SNUG)
    .background(palette().surface)
    .fill_width()
    .any()
}

fn status_color(status: Option<&str>) -> Color {
    match status.and_then(|status| status.chars().next()) {
        Some('2') => palette().success,
        Some('3') => palette().accent,
        Some('4' | '5') => palette().danger,
        _ => palette().text_muted,
    }
}

fn request_list(panel: &NetworkPanel) -> Element {
    let visible = Arc::new(panel.visible());
    let specs = columns();
    let sorted = panel.sort.map(|(column, descending)| {
        (
            Column::ALL
                .iter()
                .position(|candidate| *candidate == column)
                .unwrap_or(0),
            descending,
        )
    });
    let header = table::header(&specs, sorted, |toolbox: &mut Toolbox, at: usize| {
        if let Some(column) = Column::ALL.get(at) {
            toolbox.network.sort_by(*column);
        }
    });
    if visible.is_empty() {
        return column_of([
            header,
            empty(MaterialSymbol::SWAP_VERT, tr!("devtools.network.empty")),
        ])
        .fill()
        .any();
    }
    let start = visible
        .iter()
        .map(|request| request.started)
        .fold(f64::INFINITY, f64::min);
    let end = visible
        .iter()
        .map(|request| request.started + request.total_time.unwrap_or(0.0))
        .fold(start + 1.0, f64::max);
    let selected = (*panel.selected).clone();
    let at = selected
        .as_ref()
        .and_then(|selected| visible.iter().position(|request| request.id == *selected));
    let count = visible.len();
    let cells = Arc::clone(&visible);
    let named = Arc::clone(&visible);
    let chosen = Arc::clone(&visible);
    let list = lazy_column(count, move |slot| {
        let request = &cells[slot.index];
        request_row(&specs, request, start, end)
    })
    .uniform(ROW)
    .selected(at)
    .focus(at)
    .lit(true)
    .named(move |index| hash_of(named[index].id.as_str()))
    .on_focus(move |toolbox: &mut Toolbox, index: usize, _: Modifiers| {
        let Some(request) = chosen.get(index) else {
            return;
        };
        if let Some(live) = toolbox.live().cloned() {
            toolbox.network.select(&live, Some(request.id.clone()));
        }
    })
    .on_key(
        |toolbox: &mut Toolbox, key: Key, _: Modifiers, _: Option<usize>| match key {
            Key::Escape => {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.network.select(&live, None);
                }
                true
            }
            _ => false,
        },
    )
    .fill();
    column_of([header, list.any()]).fill().any()
}

fn request_row(specs: &[TableColumn], request: &Request, start: f64, end: f64) -> Element {
    let span = (end - start).max(1.0);
    let offset = ((request.started - start) / span).clamp(0.0, 1.0) as f32;
    let width =
        (request.total_time.unwrap_or(0.0) / span).clamp(0.0, 1.0 - f64::from(offset)) as f32;
    let blocked = request.blocked_reason.is_some();
    let status = match (&request.status, blocked) {
        (_, true) => tr!("devtools.network.blocked").to_string(),
        (Some(status), _) => status.clone(),
        (None, _) => "—".to_owned(),
    };
    let transferred = match (
        request.from_cache,
        request.from_service_worker,
        request.transferred_size,
    ) {
        (true, _, _) => tr!("devtools.network.cached").to_string(),
        (_, true, _) => tr!("devtools.network.service-worker").to_string(),
        (_, _, Some(size)) => format_bytes(size),
        _ => "—".to_owned(),
    };
    let size = request
        .content_size
        .map(format_bytes)
        .unwrap_or_else(|| "—".to_owned());
    let mime = request.mime_type.split(';').next().unwrap_or_default();
    let short_mime = mime.rsplit('/').next().unwrap_or(mime).to_owned();
    let timeline = row_of([
        spacer().width(Length::portion(offset)).any(),
        container(spacer())
            .background(match request.complete {
                true => palette().accent.with_alpha(0.7),
                false => palette().text_muted.with_alpha(0.5),
            })
            .radius(Corner::Item)
            .width(Length::portion(width.max(0.005)))
            .height(8.0)
            .any(),
        text(request.total_time.map(duration).unwrap_or_default())
            .caption()
            .muted()
            .no_wrap()
            .any(),
    ])
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
    .any();
    let id = request.id.clone();
    let url = request.url.clone();
    let row = table::cells(
        specs,
        vec![
            code(status)
                .color(status_color(request.status.as_deref()))
                .any(),
            code(request.method.clone()).any(),
            text(host_of(&request.url)).caption().no_wrap().any(),
            text(short_url(&request.url))
                .caption()
                .no_wrap()
                .color(match blocked {
                    true => palette().danger,
                    false => palette().text,
                })
                .any(),
            text(request.cause.clone())
                .caption()
                .muted()
                .no_wrap()
                .any(),
            text(short_mime).caption().muted().no_wrap().any(),
            text(transferred).caption().no_wrap().tabular().any(),
            text(size).caption().no_wrap().tabular().any(),
            timeline,
        ],
    );
    context_area(row, move || request_menu(&id, &url)).any()
}

fn request_menu(id: &str, url: &str) -> Vec<MenuItem> {
    let action = |label: Label, id: &str, run: fn(&mut Toolbox, &crate::live::Live, &str)| {
        let id = id.to_owned();
        menu_item(label).on_press(move |toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                run(toolbox, &live, &id);
            }
        })
    };
    let copied = url.to_owned();
    let opened = url.to_owned();
    let blocked = url.to_owned();
    vec![
        menu_item(tr!("devtools.network.copy-url"))
            .on_press(move || rikka_ui::clipboard::set_text(&copied)),
        action(
            tr!("devtools.network.copy-curl"),
            id,
            |toolbox, live, id| toolbox.network.copy_as_curl(live, id),
        ),
        action(
            tr!("devtools.network.copy-response"),
            id,
            |toolbox, live, id| toolbox.network.copy_response(live, id),
        ),
        menu_separator(),
        action(tr!("devtools.network.resend"), id, |toolbox, live, id| {
            toolbox.network.resend(live, id)
        }),
        menu_item(tr!("devtools.network.open-tab"))
            .on_press(move |toolbox: &mut Toolbox| toolbox.open_url(&opened)),
        menu_item(tr!("devtools.network.block-url")).on_press(move |toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.network.block(&live, &blocked);
                toolbox.network.blocking.set(true);
            }
        }),
        menu_separator(),
        menu_item(tr!("devtools.network.clear"))
            .on_press(|toolbox: &mut Toolbox| toolbox.network.clear()),
    ]
}

fn summary(panel: &NetworkPanel) -> Element {
    let requests = Arc::clone(&panel.requests);
    let count = requests.len();
    let transferred: u64 = requests
        .iter()
        .filter_map(|request| request.transferred_size)
        .sum();
    let size: u64 = requests
        .iter()
        .filter_map(|request| request.content_size)
        .sum();
    let start = requests
        .iter()
        .map(|request| request.started)
        .fold(f64::INFINITY, f64::min);
    let finish = requests
        .iter()
        .map(|request| request.started + request.total_time.unwrap_or(0.0))
        .fold(0.0, f64::max);
    let markers = *panel.markers;
    let mut parts =
        vec![tr!("devtools.network.summary-requests", count = count as i64).to_string()];
    let (transferred, size) = (format_bytes(transferred), format_bytes(size));
    parts.push(
        tr!(
            "devtools.network.summary-transferred",
            transferred = transferred.as_str(),
            size = size.as_str()
        )
        .to_string(),
    );
    if count > 0 && finish > start {
        let time = duration(finish - start);
        parts.push(tr!("devtools.network.summary-finish", time = time.as_str()).to_string());
    }
    if let (Some(loaded), true) = (markers.content_loaded, start.is_finite()) {
        parts.push(format!(
            "DOMContentLoaded: {}",
            duration((loaded - start).max(0.0))
        ));
    }
    if let (Some(loaded), true) = (markers.loaded, start.is_finite()) {
        parts.push(format!("load: {}", duration((loaded - start).max(0.0))));
    }
    container(
        text(parts.join("  ·  "))
            .caption()
            .muted()
            .no_wrap()
            .tabular(),
    )
    .padding(Inset::xy(Space::SNUG, Space::TIGHT))
    .background(palette().surface)
    .fill_width()
    .any()
}

fn details(panel: &NetworkPanel) -> Element {
    let Some(details) = (*panel.details).clone() else {
        return spacer().any();
    };
    let request = panel.request(&details.request);
    let tabs = [
        (Detail::Headers, tr!("devtools.network.headers")),
        (Detail::Cookies, tr!("devtools.network.cookies")),
        (Detail::Request, tr!("devtools.network.request")),
        (Detail::Response, tr!("devtools.network.response")),
        (Detail::Timings, tr!("devtools.network.timings")),
        (Detail::Security, tr!("devtools.network.security")),
        (Detail::Stack, tr!("devtools.network.stack")),
    ];
    let content = match (*panel.detail, request) {
        (_, None) => spacer().any(),
        (Detail::Headers, Some(request)) => headers_view(&request, &details, *panel.raw_headers),
        (Detail::Cookies, Some(_)) => cookies_view(&details),
        (Detail::Request, Some(_)) => post_view(&details),
        (Detail::Response, Some(_)) => response_view(&details),
        (Detail::Timings, Some(request)) => timings_view(&request, &details),
        (Detail::Security, Some(_)) => security_view(&details),
        (Detail::Stack, Some(_)) => stack_view(&details),
    };
    column_of([
        row_of([
            sidebar_tabs(
                &tabs,
                *panel.detail,
                |toolbox: &mut Toolbox, detail: Detail| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.network.set_detail(&live, detail);
                    }
                },
            )
            .grow(1.0),
            glyph(MaterialSymbol::CLOSE)
                .on_press(|toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.network.select(&live, None);
                    }
                })
                .tooltip(tr!("devtools.toolbox.dismiss")),
        ])
        .align_items(Align::Center)
        .fill_width()
        .any(),
        rule().any(),
        motion::swap(("detail", *panel.detail as u8), content.fill()),
    ])
    .fill()
    .any()
}

fn pair(name: &str, value: &str) -> Element {
    row_of([
        code(format!("{name}:"))
            .color(theme().syntax().color(rikka_theme::Token::Property))
            .width(Length::portion(0.35))
            .any(),
        code(value.to_owned()).min_width(0.0).grow(1.0).any(),
    ])
    .fill_width()
    .any()
}

fn header_rows(headers: &Headers) -> Vec<Element> {
    let mut sorted: Vec<&Header> = headers.headers.iter().collect();
    sorted.sort_by_key(|header| header.name.to_lowercase());
    sorted
        .into_iter()
        .map(|header| pair(&header.name, header.value.initial()))
        .collect()
}

fn headers_view(request: &Request, details: &Details, raw: bool) -> Element {
    let mut rows = vec![
        pair(tr!("devtools.network.url").as_ref(), &request.url),
        pair(tr!("devtools.network.method").as_ref(), &request.method),
    ];
    if let Some(status) = &request.status {
        rows.push(pair(
            tr!("devtools.network.status").as_ref(),
            &format!("{status} {}", request.status_text),
        ));
    }
    if !request.remote_address.is_empty() {
        let port = request
            .remote_port
            .map(|port| format!(":{port}"))
            .unwrap_or_default();
        rows.push(pair(
            tr!("devtools.network.address").as_ref(),
            &format!("{}{port}", request.remote_address),
        ));
    }
    if !request.http_version.is_empty() {
        rows.push(pair(
            tr!("devtools.network.version").as_ref(),
            &request.http_version,
        ));
    }
    if let Some(size) = request.transferred_size {
        rows.push(pair(
            tr!("devtools.network.transferred").as_ref(),
            &format_bytes(size),
        ));
    }
    if let Some(reason) = &request.blocked_reason {
        rows.push(pair(tr!("devtools.network.blocked").as_ref(), reason));
    }
    rows.push(
        row_of([
            checkbox(raw)
                .on_toggle(|toolbox: &mut Toolbox, on: bool| toolbox.network.raw_headers.set(on))
                .any(),
            text(tr!("devtools.network.raw")).caption().any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .any(),
    );
    let section = |label: Label, headers: Option<&Headers>| -> Vec<Element> {
        let mut rows = vec![heading(label)];
        match headers {
            Some(headers) if raw => rows.push(
                code(
                    headers
                        .raw_headers
                        .as_ref()
                        .map(|raw| raw.initial().to_owned())
                        .unwrap_or_default(),
                )
                .any(),
            ),
            Some(headers) => rows.extend(header_rows(headers)),
            None => rows.push(spinner().extent(Length::px(14.0)).any()),
        }
        rows
    };
    rows.extend(section(
        tr!("devtools.network.response-headers"),
        details.response_headers.as_ref(),
    ));
    rows.extend(section(
        tr!("devtools.network.request-headers"),
        details.request_headers.as_ref(),
    ));
    scrollable(column_of(rows).gap(2.0).padding(Space::SNUG).fill_width())
        .fill()
        .any()
}

fn cookie_table(cookies: &[RequestCookie]) -> Element {
    let specs = vec![
        TableColumn::new(tr!("devtools.storage.name"), 0.3),
        TableColumn::new(tr!("devtools.storage.value"), 0.7),
    ];
    column_of(
        std::iter::once(table::plain_header(&specs)).chain(cookies.iter().map(|cookie| {
            table::cells(
                &specs,
                vec![
                    code(cookie.name.clone()).any(),
                    code(cookie.value.initial().to_owned()).any(),
                ],
            )
        })),
    )
    .fill_width()
    .any()
}

fn cookies_view(details: &Details) -> Element {
    let (Some(request), Some(response)) = (&details.request_cookies, &details.response_cookies)
    else {
        return container(spinner().extent(Length::px(16.0)))
            .center()
            .fill()
            .any();
    };
    if request.is_empty() && response.is_empty() {
        return empty(MaterialSymbol::COOKIE, tr!("devtools.network.no-cookies"));
    }
    scrollable(
        column_of([
            heading(tr!("devtools.network.response-cookies")),
            cookie_table(response),
            heading(tr!("devtools.network.request-cookies")),
            cookie_table(request),
        ])
        .padding(Space::SNUG)
        .fill_width(),
    )
    .fill()
    .any()
}

fn post_view(details: &Details) -> Element {
    let Some(post) = &details.post else {
        return container(spinner().extent(Length::px(16.0)))
            .center()
            .fill()
            .any();
    };
    if post.is_empty() {
        return empty(MaterialSymbol::UPLOAD, tr!("devtools.network.no-body"));
    }
    let form: Vec<(String, String)> = url::form_urlencoded::parse(post.as_bytes())
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect();
    let looks_form = !post.contains('{') && post.contains('=') && !form.is_empty();
    let mut rows = Vec::new();
    if looks_form {
        rows.push(heading(tr!("devtools.network.form-data")));
        rows.extend(form.iter().map(|(name, value)| pair(name, value)));
    }
    rows.push(heading(tr!("devtools.network.payload")));
    rows.push(code(post.clone()).any());
    scrollable(column_of(rows).gap(2.0).padding(Space::SNUG).fill_width())
        .fill()
        .any()
}

fn response_view(details: &Details) -> Element {
    let (Some((content, _)), Some(document)) = (&details.response, &details.response_text) else {
        return container(spinner().extent(Length::px(16.0)))
            .center()
            .fill()
            .any();
    };
    if content.discarded {
        return empty(
            MaterialSymbol::HIDE_SOURCE,
            tr!("devtools.network.discarded"),
        );
    }
    let mime = content.mime_type.to_lowercase();
    if mime.starts_with("image/") && content.encoding.as_deref() == Some("base64") {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(content.text.initial().trim())
            .ok()
            .map(Arc::<[u8]>::from);
        if let Some(bytes) = bytes {
            return container(
                image(ImageSource::Bytes(bytes))
                    .fit(ImageFit::Contain)
                    .fill(),
            )
            .padding(Space::NORMAL)
            .fill()
            .any();
        }
    }
    let language = if mime.contains("json") {
        rikka_syntax::Language::named("json")
    } else if mime.contains("html") {
        rikka_syntax::Language::named("html")
    } else if mime.contains("css") {
        rikka_syntax::Language::named("css")
    } else if mime.contains("javascript") {
        rikka_syntax::Language::named("javascript")
    } else if mime.contains("xml") || mime.contains("svg") {
        rikka_syntax::Language::named("xml")
    } else {
        None
    };
    text_editor(&document.0)
        .read_only(true)
        .code(true)
        .language(language)
        .wrap(true)
        .fill()
        .any()
}

fn timings_view(request: &Request, details: &Details) -> Element {
    let Some(timings) = &details.timings else {
        return container(spinner().extent(Length::px(16.0)))
            .center()
            .fill()
            .any();
    };
    let phases = [
        (
            tr!("devtools.network.blocked-phase"),
            timings.timings.blocked,
            palette().text_muted,
        ),
        (
            tr!("devtools.network.dns"),
            timings.timings.dns,
            palette().success,
        ),
        (
            tr!("devtools.network.connect"),
            timings.timings.connect,
            palette().warning,
        ),
        (
            tr!("devtools.network.tls"),
            timings.timings.ssl,
            palette().accent,
        ),
        (
            tr!("devtools.network.send"),
            timings.timings.send,
            palette().accent,
        ),
        (
            tr!("devtools.network.wait"),
            timings.timings.wait,
            palette().danger,
        ),
        (
            tr!("devtools.network.receive"),
            timings.timings.receive,
            palette().success,
        ),
    ];
    let total = timings
        .total
        .max(phases.iter().map(|phase| phase.1.max(0.0)).sum::<f64>())
        .max(1.0);
    let mut offset = 0.0;
    let mut rows = vec![pair(
        tr!("devtools.network.started").as_ref(),
        &request.started_text,
    )];
    for (label, value, color) in phases {
        let value = value.max(0.0);
        let start = (offset / total) as f32;
        let width = (value / total) as f32;
        offset += value;
        rows.push(
            row_of([
                text(label).caption().width(Length::portion(0.25)).any(),
                row_of([
                    spacer().width(Length::portion(start)).any(),
                    container(spacer())
                        .background(color)
                        .width(Length::portion(width.max(0.003)))
                        .height(10.0)
                        .any(),
                ])
                .grow(1.0)
                .any(),
                code(duration(value)).width(70.0).any(),
            ])
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width()
            .any(),
        );
    }
    rows.push(pair(
        tr!("devtools.network.total").as_ref(),
        &duration(timings.total),
    ));
    if !timings.server.is_empty() {
        rows.push(heading(tr!("devtools.network.server-timing")));
        for (name, value, description) in &timings.server {
            let label = match description.is_empty() {
                true => name.clone(),
                false => format!("{name} ({description})"),
            };
            rows.push(pair(&label, &duration(*value)));
        }
    }
    scrollable(
        column_of(rows)
            .gap(Space::TIGHT)
            .padding(Space::SNUG)
            .fill_width(),
    )
    .fill()
    .any()
}

fn security_view(details: &Details) -> Element {
    let Some(security) = &details.security else {
        return container(spinner().extent(Length::px(16.0)))
            .center()
            .fill()
            .any();
    };
    let mut rows = Vec::new();
    let text_of = |value: &Value| match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    for name in [
        "state",
        "protocolVersion",
        "cipherSuite",
        "keaGroupName",
        "signatureSchemeName",
        "hsts",
        "hpkp",
    ] {
        if let Some(value) = security.get(name) {
            rows.push(pair(name, &text_of(value)));
        }
    }
    if let Some(certificate) = security.get("cert") {
        rows.push(heading(tr!("devtools.network.certificate")));
        for section in ["subject", "issuer", "validity", "fingerprint"] {
            if let Some(Value::Object(fields)) = certificate.get(section) {
                for (name, value) in fields {
                    rows.push(pair(&format!("{section}.{name}"), &text_of(value)));
                }
            }
        }
    }
    if let Some(error) = security
        .get("errorMessage")
        .map(text_of)
        .filter(|error| !error.is_empty())
    {
        rows.push(pair("error", &error));
    }
    if rows.is_empty() {
        return empty(MaterialSymbol::LOCK_OPEN, tr!("devtools.network.insecure"));
    }
    scrollable(column_of(rows).gap(2.0).padding(Space::SNUG).fill_width())
        .fill()
        .any()
}

fn stack_view(details: &Details) -> Element {
    let Some(stack) = &details.stack else {
        return container(spinner().extent(Length::px(16.0)))
            .center()
            .fill()
            .any();
    };
    if stack.is_empty() {
        return empty(MaterialSymbol::STACKS, tr!("devtools.network.no-stack"));
    }
    let rows = stack.iter().map(|frame| {
        let name = frame
            .function_name
            .clone()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "<anonymous>".to_owned());
        let url = frame.filename.clone();
        let line = frame.line_number;
        let column = frame.column_number.saturating_sub(1);
        row_of([
            code(name).grow(1.0).any(),
            button(
                text(format!("{}:{line}", short_url(&url)))
                    .caption()
                    .no_wrap(),
            )
            .ghost()
            .small()
            .on_press(move |toolbox: &mut Toolbox| toolbox.reveal_source(&url, line, column))
            .any(),
        ])
        .align_items(Align::Center)
        .any()
    });
    scrollable(column_of(rows).padding(Space::SNUG).fill_width())
        .fill()
        .any()
}
