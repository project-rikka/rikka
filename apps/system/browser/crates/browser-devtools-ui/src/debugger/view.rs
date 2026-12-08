use std::collections::BTreeMap;
use std::sync::Arc;

use browser_devtools::{ActorId, SourceForm, Step};
use rikka_app::prelude::*;
use rikka_ui::hash_of;

use crate::debugger::{BreakpointKind, DebuggerPanel, Formatting, OpenSource, source_label};
use crate::toolbox::Toolbox;
use crate::widgets::object::{self, NodeId};
use crate::widgets::{ROW, code, empty, glyph, heading, layered, toggle, tree};

const SOURCES: &str = "rikka-browser-devtools-sources";

fn language_of(source: Option<&SourceForm>, pretty: bool) -> Option<rikka_syntax::Language> {
    let url = source
        .and_then(|source| source.url.clone())
        .unwrap_or_default();
    let path = url.split(['?', '#']).next().unwrap_or_default();
    if pretty || path.ends_with(".js") || path.ends_with(".mjs") || path.ends_with(".cjs") {
        return rikka_syntax::Language::named("javascript");
    }
    if source.is_some_and(|source| source.is_inline_source)
        || path.ends_with(".html")
        || path.ends_with('/')
    {
        return rikka_syntax::Language::named("html");
    }
    if path.ends_with(".ts") {
        return rikka_syntax::Language::named("typescript");
    }
    rikka_syntax::Language::named("javascript")
}

pub(crate) fn view(toolbox: &Toolbox) -> Element {
    let panel = &toolbox.debugger;
    let (left, right) = *panel.ratios;
    let center_and_right = split(
        Axis::Horizontal,
        right,
        component(|toolbox: &Toolbox| &toolbox.debugger, editor_area),
        component(|toolbox: &Toolbox| &toolbox.debugger, sidebar),
    )
    .on_resize(|toolbox: &mut Toolbox, ratio: f32| toolbox.debugger.set_ratios(None, Some(ratio)))
    .fill();
    split(
        Axis::Horizontal,
        left,
        component(|toolbox: &Toolbox| &toolbox.debugger, sources_tree),
        center_and_right,
    )
    .on_resize(|toolbox: &mut Toolbox, ratio: f32| toolbox.debugger.set_ratios(Some(ratio), None))
    .fill()
    .any()
}

#[derive(Clone, Debug)]
enum SourceRow {
    Folder {
        path: String,
        label: String,
        depth: usize,
        open: bool,
    },
    File {
        actor: ActorId,
        label: String,
        depth: usize,
        blackboxed: bool,
    },
    Group(String),
}

fn source_rows(panel: &DebuggerPanel) -> Vec<SourceRow> {
    let filter = panel.filter.text().to_lowercase();
    let sources = Arc::clone(&panel.sources);
    let mut rows = Vec::new();
    if !filter.is_empty() {
        for source in sources.iter() {
            let label = source_label(source);
            if label.to_lowercase().contains(&filter) {
                rows.push(SourceRow::File {
                    actor: source.actor.clone(),
                    label,
                    depth: 0,
                    blackboxed: source.is_black_boxed,
                });
            }
        }
        return rows;
    }
    let mut hosts: BTreeMap<String, BTreeMap<String, Vec<&SourceForm>>> = BTreeMap::new();
    for source in sources.iter() {
        let url = source.url.clone().unwrap_or_default();
        let (host, path) = match url::Url::parse(&url) {
            Ok(parsed) if parsed.host_str().is_some() => (
                parsed.host_str().unwrap_or_default().to_owned(),
                parsed.path().to_owned(),
            ),
            Ok(parsed) => (format!("{}:", parsed.scheme()), parsed.path().to_owned()),
            Err(_) => (tr!("devtools.debugger.no-url").to_string(), String::new()),
        };
        let folder = path
            .rsplit_once('/')
            .map(|(folder, _)| folder.to_owned())
            .unwrap_or_default();
        hosts
            .entry(host)
            .or_default()
            .entry(folder)
            .or_default()
            .push(source);
    }
    let expanded = Arc::clone(&panel.expanded_folders);
    rows.push(SourceRow::Group(
        tr!("devtools.debugger.main-thread").to_string(),
    ));
    for (host, folders) in hosts {
        let host_open = !expanded.contains(&format!("!{host}"));
        rows.push(SourceRow::Folder {
            path: format!("!{host}"),
            label: host.clone(),
            depth: 0,
            open: host_open,
        });
        if !host_open {
            continue;
        }
        for (folder, files) in folders {
            let depth = match folder.is_empty() {
                true => 1,
                false => {
                    let key = format!("{host}{folder}");
                    let open = expanded.contains(&key);
                    rows.push(SourceRow::Folder {
                        path: key,
                        label: folder.trim_start_matches('/').to_owned(),
                        depth: 1,
                        open,
                    });
                    if !open {
                        continue;
                    }
                    2
                }
            };
            for source in files {
                let url = source.url.clone().unwrap_or_default();
                let name = crate::widgets::short_url(&url);
                rows.push(SourceRow::File {
                    actor: source.actor.clone(),
                    label: match name.is_empty() {
                        true => source_label(source),
                        false => name,
                    },
                    depth,
                    blackboxed: source.is_black_boxed,
                });
            }
        }
    }
    let workers = Arc::clone(&panel.worker_list);
    if !workers.is_empty() {
        rows.push(SourceRow::Group(
            tr!("devtools.debugger.workers").to_string(),
        ));
        for (_, url) in workers.iter() {
            rows.push(SourceRow::Group(crate::widgets::short_url(url)));
        }
    }
    rows
}

fn sources_tree(panel: &DebuggerPanel) -> Element {
    let rows = Arc::new(source_rows(panel));
    let shown = panel.shown.as_ref().map(|open| open.actor.clone());
    let count = rows.len();
    let cells = Arc::clone(&rows);
    let named = Arc::clone(&rows);
    let list = lazy_column(count, move |slot| match &cells[slot.index] {
        SourceRow::Group(label) => crate::widgets::heading(Label::from(label.clone())),
        SourceRow::Folder {
            path,
            label,
            depth,
            open,
        } => {
            let path = path.clone();
            container(tree::row(
                *depth,
                Some(tree::twisty(*open).any()),
                row_of([
                    icon(match depth {
                        0 => MaterialSymbol::LANGUAGE,
                        _ => MaterialSymbol::FOLDER,
                    })
                    .extent(Length::px(14.0))
                    .any(),
                    text(label.clone()).caption().no_wrap().min_width(0.0).any(),
                ])
                .gap(Space::TIGHT)
                .align_items(Align::Center)
                .any(),
            ))
            .on_press(move |toolbox: &mut Toolbox| toolbox.debugger.toggle_folder(&path))
            .height(ROW)
            .fill_width()
            .any()
        }
        SourceRow::File {
            actor,
            label,
            depth,
            blackboxed,
        } => {
            let chosen = shown.as_ref() == Some(actor);
            let opened = actor.clone();
            let menu_actor = actor.clone();
            let blackboxed = *blackboxed;
            let row = container(tree::row(
                *depth,
                None,
                row_of([
                    icon(match blackboxed {
                        true => MaterialSymbol::VISIBILITY_OFF,
                        false => MaterialSymbol::DESCRIPTION,
                    })
                    .extent(Length::px(14.0))
                    .any(),
                    text(label.clone())
                        .caption()
                        .no_wrap()
                        .color(match (chosen, blackboxed) {
                            (true, _) => palette().accent,
                            (false, true) => palette().text_muted,
                            (false, false) => palette().text,
                        })
                        .min_width(0.0)
                        .any(),
                ])
                .gap(Space::TIGHT)
                .align_items(Align::Center)
                .any(),
            ))
            .on_press(move |toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox
                        .debugger
                        .open_source(&live, &opened, Formatting::Original);
                }
            })
            .height(ROW)
            .fill_width();
            context_area(row, move || {
                let actor = menu_actor.clone();
                let pretty = menu_actor.clone();
                vec![
                    menu_item(match blackboxed {
                        true => tr!("devtools.debugger.unignore"),
                        false => tr!("devtools.debugger.ignore"),
                    })
                    .on_press(move |toolbox: &mut Toolbox| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.debugger.blackbox(&live, &actor);
                        }
                    }),
                    menu_item(tr!("devtools.debugger.pretty-print")).on_press(
                        move |toolbox: &mut Toolbox| {
                            if let Some(live) = toolbox.live().cloned() {
                                let indent = toolbox.preferences().indent;
                                toolbox.debugger.open_source(
                                    &live,
                                    &pretty,
                                    Formatting::Pretty { indent },
                                );
                            }
                        },
                    ),
                ]
            })
            .any()
        }
    })
    .uniform(ROW)
    .named(move |index| match &named[index] {
        SourceRow::Group(label) => hash_of((SOURCES, "group", label.as_str())),
        SourceRow::Folder { path, .. } => hash_of((SOURCES, "folder", path.as_str())),
        SourceRow::File { actor, .. } => hash_of((SOURCES, "file", actor.as_str())),
    })
    .fill();
    column_of([
        crate::widgets::bar([search_field(&panel.filter)
            .placeholder(tr!("devtools.debugger.filter-sources"))
            .control_size(ControlSize::Small)
            .fill_width()
            .any()]),
        list.any(),
    ])
    .fill()
    .any()
}

fn editor_area(panel: &DebuggerPanel) -> Element {
    let open = Arc::clone(&panel.open);
    if open.is_empty() {
        return empty(
            MaterialSymbol::DESCRIPTION,
            tr!("devtools.debugger.no-source"),
        );
    }
    let shown = (*panel.shown).clone();
    let selected = shown
        .as_ref()
        .and_then(|shown| open.iter().position(|candidate| candidate == shown))
        .unwrap_or(0);
    let strip = tabs(selected)
        .items(open.iter().map(|candidate| {
            let label = panel
                .source(&candidate.actor)
                .map(|source| crate::widgets::short_url(&source_label(source)))
                .unwrap_or_default();
            let label = match candidate.formatting.is_pretty() {
                true => format!("{label} {}", tr!("devtools.debugger.formatted")),
                false => label,
            };
            tab(label)
        }))
        .control_size(ControlSize::Small)
        .on_select(|toolbox: &mut Toolbox, index: usize| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.debugger.select_tab(&live, index);
            }
        })
        .on_close(|toolbox: &mut Toolbox, index: usize| toolbox.debugger.close_source(index));
    let body = match shown
        .as_ref()
        .and_then(|shown| Some((shown.clone(), panel.document(shown)?.clone())))
    {
        Some((open, document)) => editor(panel, &open, &document),
        None => container(spinner().extent(Length::px(18.0)))
            .center()
            .fill()
            .any(),
    };
    let edit = panel.edit.as_ref().map(|edit| {
        let label = match edit.kind {
            BreakpointKind::Log => tr!("devtools.debugger.log-point", line = i64::from(edit.line)),
            _ => tr!("devtools.debugger.condition", line = i64::from(edit.line)),
        };
        motion::unfold(
            "breakpoint-edit",
            crate::widgets::bar([
                text(label).caption().no_wrap().any(),
                text_field(&edit.document)
                    .control_size(ControlSize::Small)
                    .autofocus(true)
                    .on_submit(|toolbox: &mut Toolbox| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.debugger.commit_breakpoint_edit(&live);
                        }
                    })
                    .on_key(|toolbox: &mut Toolbox, key: Key, _: Modifiers| match key {
                        Key::Escape => {
                            toolbox.debugger.cancel_breakpoint_edit();
                            true
                        }
                        _ => false,
                    })
                    .grow(1.0)
                    .any(),
            ]),
        )
    });
    let menu = panel
        .gutter_menu
        .as_ref()
        .zip(shown.clone())
        .map(|((line, at), shown)| gutter_menu(*line, *at, shown.actor));
    let base = column_of(
        [
            Some(strip.fill_width().any()),
            edit,
            Some(find_mark("devtools-debugger-find")),
            Some(body.fill()),
            Some(
                find_bar(&panel.search)
                    .anchored_to("devtools-debugger-find")
                    .on_action(|toolbox: &mut Toolbox, action| toolbox.debugger.search.act(action))
                    .any(),
            ),
        ]
        .into_iter()
        .flatten(),
    )
    .fill()
    .any();
    layered(base, menu.into_iter().collect())
}

fn editor(panel: &DebuggerPanel, open: &OpenSource, document: &TextDocument) -> Element {
    let source = panel.source(&open.actor);
    let marks = match open.formatting.is_pretty() {
        true => Marks::default(),
        false => Marks::new(panel.breakpoints_in(&open.actor).into_iter().map(
            |(line, breakpoint)| {
                let marker = match (breakpoint.enabled, breakpoint.kind()) {
                    (false, _) => Marker::DisabledBreakpoint,
                    (true, BreakpointKind::Plain) => Marker::Breakpoint,
                    (true, BreakpointKind::Conditional) => Marker::ConditionalBreakpoint,
                    (true, BreakpointKind::Log) => Marker::Logpoint,
                };
                (line.saturating_sub(1) as usize, marker)
            },
        )),
    };
    let actor = open.actor.clone();
    let pretty = open.formatting.is_pretty();
    let search = panel.search.clone();
    text_editor(document)
        .read_only(true)
        .code(true)
        .language(language_of(source, open.formatting.is_pretty()))
        .marks(marks)
        .current_line(
            panel
                .current_line()
                .map(|line| line.saturating_sub(1) as usize),
        )
        .search(&panel.search)
        .on_gutter_press(
            move |toolbox: &mut Toolbox, line: usize, button: PointerButton, at: Point| {
                if pretty {
                    return;
                }
                let line = line as u32 + 1;
                match button {
                    PointerButton::Secondary => toolbox.debugger.gutter_menu.set(Some((line, at))),
                    _ => {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox
                                .debugger
                                .toggle_breakpoint(&live, &actor, line, None);
                        }
                    }
                }
            },
        )
        .on_key(
            move |_: &mut Toolbox, key: Key, modifiers: Modifiers| match key {
                Key::Char('f') if modifiers.control => {
                    search.open(None);
                    true
                }
                _ => false,
            },
        )
        .fill()
        .any()
}

fn gutter_menu(line: u32, at: Point, actor: ActorId) -> Element {
    let item = |label: Label, kind: Option<BreakpointKind>| {
        let actor = actor.clone();
        menu_item(label).on_press(move |toolbox: &mut Toolbox| {
            toolbox.debugger.gutter_menu.set(None);
            match kind {
                Some(kind) => toolbox.debugger.begin_breakpoint_edit(&actor, line, kind),
                None => {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox
                            .debugger
                            .toggle_breakpoint(&live, &actor, line, None);
                    }
                }
            }
        })
    };
    menu()
        .items([
            item(tr!("devtools.debugger.toggle-breakpoint"), None),
            item(
                tr!("devtools.debugger.add-condition"),
                Some(BreakpointKind::Conditional),
            ),
            item(tr!("devtools.debugger.add-log"), Some(BreakpointKind::Log)),
        ])
        .on_dismiss(|toolbox: &mut Toolbox| toolbox.debugger.gutter_menu.set(None))
        .build()
        .anchored(Anchor::at(at))
}

fn section(
    panel: &DebuggerPanel,
    key: &'static str,
    label: Label,
    content: Vec<Element>,
) -> Element {
    let open = !panel.collapsed_sections.contains(key);
    let head = container(
        row_of([
            tree::twisty(open).any(),
            text(label).caption().semibold().no_wrap().any(),
        ])
        .align_items(Align::Center),
    )
    .on_press(move |toolbox: &mut Toolbox| toolbox.debugger.toggle_section(key))
    .padding(Inset::xy(Space::TIGHT, 2.0))
    .background(palette().surface)
    .fill_width()
    .any();
    let body = open.then(|| {
        column_of(content)
            .padding(Inset::xy(Space::TIGHT, Space::TIGHT))
            .fill_width()
            .any()
    });
    column_of(std::iter::once(head).chain(body))
        .fill_width()
        .any()
}

fn sidebar(panel: &DebuggerPanel) -> Element {
    let paused = (*panel.paused).clone();
    let running = paused.is_none();
    let controls = crate::widgets::bar([
        glyph(match running {
            true => MaterialSymbol::PAUSE,
            false => MaterialSymbol::PLAY_ARROW,
        })
        .on_press(|toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.debugger.resume(&live);
            }
        })
        .tooltip(
            Tooltip::new(match running {
                true => tr!("devtools.debugger.pause"),
                false => tr!("devtools.debugger.resume"),
            })
            .shortcut(crate::widgets::chord("F8")),
        ),
        step_button(
            MaterialSymbol::REDO,
            tr!("devtools.debugger.step-over"),
            "F10",
            Step::Over,
            !running,
        ),
        step_button(
            MaterialSymbol::SOUTH,
            tr!("devtools.debugger.step-in"),
            "F11",
            Step::In,
            !running,
        ),
        step_button(
            MaterialSymbol::NORTH,
            tr!("devtools.debugger.step-out"),
            "Shift+F11",
            Step::Out,
            !running,
        ),
        crate::widgets::separator(),
        toggle(MaterialSymbol::LAYERS_CLEAR, *panel.skip)
            .on_press(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.debugger.toggle_skip(&live);
                }
            })
            .tooltip(tr!("devtools.debugger.skip")),
    ]);
    let mut parts: Vec<Element> = vec![controls];
    if let Some(paused) = &paused {
        parts.push(
            container(
                text(tr!(
                    "devtools.debugger.paused",
                    reason = why_label(&paused.why).as_str()
                ))
                .caption()
                .color(palette().on_warning),
            )
            .padding(Inset::xy(Space::SNUG, Space::TIGHT))
            .background(palette().warning)
            .fill_width()
            .any(),
        );
    }
    let pause_exceptions = *panel.pause_exceptions;
    let pause_caught = *panel.pause_caught;
    parts.push(
        column_of([
            labeled_checkbox(
                tr!("devtools.debugger.pause-exceptions"),
                pause_exceptions,
                move |toolbox: &mut Toolbox, on: bool| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox
                            .debugger
                            .set_pause_on_exceptions(&live, on, pause_caught);
                    }
                },
            ),
            labeled_checkbox(
                tr!("devtools.debugger.pause-caught"),
                pause_caught,
                move |toolbox: &mut Toolbox, on: bool| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox
                            .debugger
                            .set_pause_on_exceptions(&live, pause_exceptions, on);
                    }
                },
            ),
        ])
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .any(),
    );
    parts.push(section(
        panel,
        "watch",
        tr!("devtools.debugger.watch"),
        watch_rows(panel),
    ));
    parts.push(section(
        panel,
        "breakpoints",
        tr!("devtools.debugger.breakpoints"),
        breakpoint_rows(panel),
    ));
    if let Some(paused) = &paused {
        let frames = paused.frames.iter().enumerate().map(|(index, frame)| {
            let name = frame
                .display_name
                .clone()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "<anonymous>".to_owned());
            let location = frame
                .location
                .as_ref()
                .map(|location| {
                    let url = panel
                        .source(&location.actor)
                        .map(source_label)
                        .unwrap_or_default();
                    format!("{}:{}", crate::widgets::short_url(&url), location.line)
                })
                .unwrap_or_default();
            let chosen = index == paused.selected;
            container(
                row_of([
                    code(name)
                        .color(match chosen {
                            true => palette().accent,
                            false => palette().text,
                        })
                        .grow(1.0)
                        .min_width(0.0)
                        .any(),
                    text(location).caption().muted().no_wrap().any(),
                ])
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
            .padding(Inset::xy(Space::TIGHT, 2.0))
            .background(match chosen {
                true => palette().selection.with_alpha(0.3),
                false => Color::rgba(0.0, 0.0, 0.0, 0.0),
            })
            .on_press(move |toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.debugger.select_frame(&live, index);
                    toolbox.refresh_watches();
                }
            })
            .fill_width()
            .any()
        });
        parts.push(section(
            panel,
            "stack",
            tr!("devtools.debugger.call-stack"),
            frames.collect(),
        ));
        let scopes = panel
            .scope_rows()
            .iter()
            .map(|row| {
                object::row_view(row, |toolbox: &mut Toolbox, node: NodeId| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.debugger.toggle_scope(&live, node);
                    }
                })
            })
            .collect();
        parts.push(section(
            panel,
            "scopes",
            tr!("devtools.debugger.scopes"),
            scopes,
        ));
    }
    parts.push(section(
        panel,
        "xhr",
        tr!("devtools.debugger.xhr-breakpoints"),
        xhr_rows(panel),
    ));
    parts.push(section(
        panel,
        "events",
        tr!("devtools.debugger.event-breakpoints"),
        event_rows(panel),
    ));
    scrollable(column_of(parts).fill_width()).fill().any()
}

fn why_label(why: &str) -> String {
    match why {
        "breakpoint" => tr!("devtools.debugger.why-breakpoint").to_string(),
        "debuggerStatement" => tr!("devtools.debugger.why-debugger").to_string(),
        "exception" => tr!("devtools.debugger.why-exception").to_string(),
        "resumeLimit" => tr!("devtools.debugger.why-step").to_string(),
        "XHR" => tr!("devtools.debugger.why-xhr").to_string(),
        "eventBreakpoint" => tr!("devtools.debugger.why-event").to_string(),
        "mutationBreakpoint" => tr!("devtools.debugger.why-mutation").to_string(),
        other => other.to_owned(),
    }
}

fn step_button(
    symbol: MaterialSymbol,
    label: Label,
    chord: &'static str,
    step: Step,
    enabled: bool,
) -> Element {
    glyph(symbol)
        .enabled(enabled)
        .on_press(move |toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.debugger.step(&live, step);
            }
        })
        .tooltip(Tooltip::new(label).shortcut(crate::widgets::chord(chord)))
}

fn labeled_checkbox(
    label: Label,
    on: bool,
    toggle: impl Fn(&mut Toolbox, bool) + 'static,
) -> Element {
    row_of([
        checkbox(on).on_toggle(toggle).any(),
        text(label).caption().no_wrap().any(),
    ])
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .any()
}

fn watch_rows(panel: &DebuggerPanel) -> Vec<Element> {
    let mut rows: Vec<Element> = panel
        .watches
        .iter()
        .map(|watch| {
            let id = watch.id;
            let value = match &watch.value {
                Some(value) => value.view().no_wrap().min_width(0.0).any(),
                None => text(tr!("devtools.debugger.unavailable"))
                    .caption()
                    .muted()
                    .any(),
            };
            row_of([
                code(format!("{}: ", watch.expression))
                    .color(theme().syntax().color(rikka_theme::Token::Property))
                    .any(),
                value.grow(1.0),
                glyph(MaterialSymbol::CLOSE)
                    .on_press(move |toolbox: &mut Toolbox| toolbox.debugger.remove_watch(id))
                    .tooltip(tr!("devtools.debugger.remove-watch")),
            ])
            .align_items(Align::Center)
            .any()
        })
        .collect();
    rows.push(
        text_field(&panel.watch_input)
            .placeholder(tr!("devtools.debugger.add-watch"))
            .control_size(ControlSize::Small)
            .on_submit(|toolbox: &mut Toolbox| {
                if toolbox.debugger.add_watch() {
                    toolbox.refresh_watches();
                }
            })
            .fill_width()
            .any(),
    );
    rows
}

fn breakpoint_rows(panel: &DebuggerPanel) -> Vec<Element> {
    if panel.breakpoints.is_empty() {
        return vec![
            text(tr!("devtools.debugger.no-breakpoints"))
                .caption()
                .muted()
                .any(),
        ];
    }
    let mut rows: Vec<Element> = panel
        .breakpoints
        .iter()
        .enumerate()
        .map(|(index, breakpoint)| {
            let url = breakpoint.location.url.clone().unwrap_or_default();
            let line = breakpoint.location.line;
            let label = format!("{}:{}", crate::widgets::short_url(&url), line);
            let target = breakpoint.location.clone();
            let enabled = breakpoint.enabled;
            let detail = breakpoint
                .options
                .log_value
                .clone()
                .or_else(|| breakpoint.options.condition.clone())
                .unwrap_or_else(|| breakpoint.label.clone());
            row_of([
                checkbox(enabled)
                    .on_toggle(move |toolbox: &mut Toolbox, on: bool| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.debugger.set_breakpoint_enabled(&live, index, on);
                        }
                    })
                    .any(),
                container(
                    column_of([
                        text(label).caption().no_wrap().any(),
                        code(detail).muted().min_width(0.0).any(),
                    ])
                    .min_width(0.0),
                )
                .on_press(
                    move |toolbox: &mut Toolbox| match (&target.url, &target.source) {
                        (Some(url), _) => {
                            toolbox.reveal_source(url, target.line, target.column.unwrap_or(0))
                        }
                        (None, Some(source)) => toolbox.reveal_source_actor(source, target.line, 0),
                        (None, None) => {}
                    },
                )
                .grow(1.0)
                .min_width(0.0)
                .any(),
                glyph(MaterialSymbol::CLOSE)
                    .on_press(move |toolbox: &mut Toolbox| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.debugger.remove_breakpoint(&live, index);
                        }
                    })
                    .tooltip(tr!("devtools.debugger.remove-breakpoint")),
            ])
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .any()
        })
        .collect();
    rows.push(
        button(text(tr!("devtools.debugger.remove-all")).caption())
            .ghost()
            .small()
            .on_press(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.debugger.remove_all_breakpoints(&live);
                }
            })
            .any(),
    );
    rows
}

fn xhr_rows(panel: &DebuggerPanel) -> Vec<Element> {
    let mut rows: Vec<Element> = panel
        .xhr
        .iter()
        .map(|path| {
            let removed = path.clone();
            let label = match path.is_empty() {
                true => tr!("devtools.debugger.any-url").to_string(),
                false => path.clone(),
            };
            row_of([
                code(label).grow(1.0).any(),
                glyph(MaterialSymbol::CLOSE)
                    .on_press(move |toolbox: &mut Toolbox| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.debugger.remove_xhr(&live, &removed);
                        }
                    })
                    .tooltip(tr!("devtools.debugger.remove-breakpoint")),
            ])
            .align_items(Align::Center)
            .any()
        })
        .collect();
    rows.push(
        text_field(&panel.xhr_input)
            .placeholder(tr!("devtools.debugger.xhr-placeholder"))
            .control_size(ControlSize::Small)
            .on_submit(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.debugger.add_xhr(&live);
                }
            })
            .fill_width()
            .any(),
    );
    rows
}

fn event_rows(panel: &DebuggerPanel) -> Vec<Element> {
    let active = Arc::clone(&panel.active_events);
    let mut rows = Vec::new();
    for group in panel.event_groups.iter() {
        rows.push(heading(Label::from(group.name.clone())));
        for event in &group.events {
            let id = event.id.clone();
            rows.push(labeled_checkbox(
                Label::from(event.name.clone()),
                active.contains(&event.id),
                move |toolbox: &mut Toolbox, _: bool| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.debugger.toggle_event_breakpoint(&live, &id);
                    }
                },
            ));
        }
    }
    rows
}
