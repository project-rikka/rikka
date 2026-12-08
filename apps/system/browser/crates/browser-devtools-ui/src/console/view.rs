use std::sync::Arc;

use browser_devtools::{Grip, StackFrame};
use rikka_app::prelude::*;
use rikka_ui::hash_of;
use serde_json::Value;

use crate::console::{Category, ConsolePanel, Grouping, Level, Message};
use crate::preferences::Preferences;
use crate::toolbox::Toolbox;
use crate::widgets::object::{self, NodeId};
use crate::widgets::reps::{self, Mode};
use crate::widgets::{GLYPH, INDENT, ROW, chip, code, glyph, tree};

const INPUT_LINES: std::ops::RangeInclusive<f32> = 28.0..=240.0;
const COMPLETIONS: usize = 8;

pub(crate) fn view(panel: &ConsolePanel, preferences: &Preferences) -> Element {
    column_of([
        toolbar(panel, preferences),
        rule().any(),
        component_with(
            |panel: &ConsolePanel| panel,
            preferences.timestamps,
            messages,
        )
        .fill(),
        rule().any(),
        component(|panel: &ConsolePanel| panel, input),
    ])
    .fill()
    .any()
}

fn toolbar(panel: &ConsolePanel, preferences: &Preferences) -> Element {
    let filters = *panel.filters;
    let persist = preferences.persist_logs;
    let timestamps = preferences.timestamps;
    let level = |label: Label, on: bool, flip: fn(&mut crate::console::Filters)| {
        chip(label, on)
            .on_press(move |toolbox: &mut Toolbox| toolbox.set_console_filters(flip))
            .any()
    };
    crate::widgets::bar([
        glyph(MaterialSymbol::DELETE_SWEEP)
            .on_press(|toolbox: &mut Toolbox| toolbox.console.clear())
            .tooltip(
                Tooltip::new(tr!("devtools.console.clear"))
                    .shortcut(crate::widgets::chord("Ctrl+L")),
            ),
        search_field(&panel.filter)
            .placeholder(tr!("devtools.console.filter"))
            .control_size(ControlSize::Small)
            .on_change(|toolbox: &mut Toolbox| toolbox.console.filter_changed())
            .width(180.0)
            .any(),
        level(tr!("devtools.console.errors"), filters.errors, |filters| {
            filters.errors = !filters.errors
        }),
        level(
            tr!("devtools.console.warnings"),
            filters.warnings,
            |filters| filters.warnings = !filters.warnings,
        ),
        level(tr!("devtools.console.logs"), filters.logs, |filters| {
            filters.logs = !filters.logs
        }),
        level(tr!("devtools.console.info"), filters.info, |filters| {
            filters.info = !filters.info
        }),
        level(tr!("devtools.console.debug"), filters.debug, |filters| {
            filters.debug = !filters.debug
        }),
        crate::widgets::separator(),
        level(tr!("devtools.console.css"), filters.css, |filters| {
            filters.css = !filters.css
        }),
        level(tr!("devtools.console.xhr"), filters.xhr, |filters| {
            filters.xhr = !filters.xhr
        }),
        level(
            tr!("devtools.console.requests"),
            filters.requests,
            |filters| filters.requests = !filters.requests,
        ),
        spacer().grow(1.0).any(),
        menu_button(
            icon(MaterialSymbol::SETTINGS).extent(Length::px(GLYPH)),
            move || {
                vec![
                    menu_item(tr!("devtools.console.persist"))
                        .selected(persist)
                        .on_press(move |toolbox: &mut Toolbox| toolbox.set_persist_logs(!persist)),
                    menu_item(tr!("devtools.console.timestamps"))
                        .selected(timestamps)
                        .on_press(move |toolbox: &mut Toolbox| toolbox.set_timestamps(!timestamps)),
                ]
            },
        )
        .ghost()
        .icon_only()
        .small()
        .focusless()
        .align_end()
        .any(),
    ])
}

fn messages(panel: &ConsolePanel, timestamps: &bool) -> Element {
    let timestamps = *timestamps;
    let visible: Arc<Vec<Arc<Message>>> = Arc::new(panel.visible());
    if visible.is_empty() {
        return spacer().fill().any();
    }
    let collapsed = Arc::clone(&panel.collapsed);
    let stacks = Arc::clone(&panel.stacks);
    let trees: Vec<Option<Vec<object::Row>>> = visible
        .iter()
        .map(|message| panel.tree(message.id).map(object::ObjectTree::rows))
        .collect();
    let trees = Arc::new(trees);
    let count = visible.len();
    let named = Arc::clone(&visible);
    let cells = Arc::clone(&visible);
    lazy_column(count, move |slot| {
        let message = &cells[slot.index];
        message_view(
            message,
            timestamps,
            collapsed.contains(&message.id),
            stacks.contains(&message.id),
            trees[slot.index].as_deref(),
        )
    })
    .named(move |index| hash_of(named[index].id))
    .follow(true)
    .padding(Inset::xy(0.0, Space::TIGHT))
    .fill()
    .any()
}

fn level_icon(message: &Message) -> (MaterialSymbol, Color) {
    match (message.category, message.level) {
        (Category::Input, _) => (MaterialSymbol::CHEVRON_RIGHT, palette().accent),
        (Category::Output, Level::Error) => (MaterialSymbol::ERROR, palette().danger),
        (Category::Output, _) => (MaterialSymbol::CHEVRON_LEFT, palette().text_muted),
        (Category::Navigation, _) => (MaterialSymbol::OPEN_IN_BROWSER, palette().text_muted),
        (_, Level::Error) => (MaterialSymbol::ERROR, palette().danger),
        (_, Level::Warning) => (MaterialSymbol::WARNING, palette().warning),
        (_, Level::Info) => (MaterialSymbol::INFO, palette().accent),
        (_, Level::Debug) => (MaterialSymbol::BUG_REPORT, palette().text_muted),
        (Category::Xhr | Category::Request, _) => (MaterialSymbol::SWAP_VERT, palette().text_muted),
        (_, Level::Log) => (MaterialSymbol::CIRCLE, Color::rgba(0.0, 0.0, 0.0, 0.0)),
    }
}

fn row_tint(message: &Message) -> Color {
    match message.level {
        Level::Error => palette().danger.with_alpha(0.08),
        Level::Warning => palette().warning.with_alpha(0.08),
        _ => Color::rgba(0.0, 0.0, 0.0, 0.0),
    }
}

fn timestamp(milliseconds: f64) -> String {
    jiff::Timestamp::from_millisecond(milliseconds as i64)
        .ok()
        .map(|stamp| {
            stamp
                .to_zoned(jiff::tz::TimeZone::system())
                .strftime("%H:%M:%S%.3f")
                .to_string()
        })
        .unwrap_or_default()
}

fn location_link(location: &crate::console::Location) -> Element {
    let label = format!(
        "{}:{}",
        crate::widgets::short_url(&location.url),
        location.line
    );
    let location = location.clone();
    button(text(label).caption().muted().no_wrap())
        .ghost()
        .small()
        .focusless()
        .on_press(move |toolbox: &mut Toolbox| match &location.source {
            Some(source) => toolbox.reveal_source_actor(
                source,
                location.line,
                location.column.saturating_sub(1),
            ),
            None => toolbox.reveal_source(
                &location.url,
                location.line,
                location.column.saturating_sub(1),
            ),
        })
        .any()
}

fn message_view(
    message: &Message,
    timestamps: bool,
    collapsed: bool,
    stack_shown: bool,
    tree: Option<&[object::Row]>,
) -> Element {
    let id = message.id;
    let (symbol, tint) = level_icon(message);
    let mut head: Vec<Element> = Vec::new();
    head.push(spacer().width(message.depth as f32 * INDENT).any());
    match message.grouping {
        Grouping::Start { .. } => head.push(
            tree::twisty(!collapsed)
                .on_press(move |toolbox: &mut Toolbox| toolbox.console.toggle_group(id))
                .any(),
        ),
        _ if !message.objects.is_empty() || !message.stack.is_empty() => {
            let expanded = tree.is_some() || stack_shown;
            let has_objects = !message.objects.is_empty();
            head.push(
                tree::twisty(expanded)
                    .on_press(move |toolbox: &mut Toolbox| {
                        let Some(live) = toolbox.live().cloned() else {
                            return;
                        };
                        match has_objects {
                            true => toolbox.console.toggle_object(&live, id, None),
                            false => toolbox.console.toggle_stack(id),
                        }
                    })
                    .any(),
            );
        }
        _ => head.push(spacer().width(14.0).any()),
    }
    head.push(icon(symbol).extent(Length::px(14.0)).color(tint).any());
    if timestamps && message.timestamp > 0.0 {
        head.push(code(timestamp(message.timestamp)).muted().any());
    }
    let body = match message.category {
        Category::Input => crate::widgets::highlighted(message.body.text(), "javascript")
            .min_width(0.0)
            .grow(1.0)
            .any(),
        _ => message.body.view().min_width(0.0).grow(1.0).any(),
    };
    head.push(body);
    if let Some(url) = message.doc_url.clone() {
        head.push(
            button(text(tr!("devtools.console.learn-more")).caption())
                .ghost()
                .small()
                .on_press(move |toolbox: &mut Toolbox| toolbox.open_url(&url))
                .any(),
        );
    }
    if message.repeat > 1 {
        head.push(count_badge(message.repeat).any());
    }
    if let Some(location) = &message.location {
        head.push(location_link(location));
    }
    let mut lines: Vec<Element> = vec![
        row_of(head)
            .gap(Space::TIGHT)
            .align_items(Align::Start)
            .min_height(ROW)
            .fill_width()
            .any(),
    ];
    if let Some(table) = &message.table {
        lines.push(table_view(table));
    }
    if stack_shown || (tree.is_some() && !message.stack.is_empty()) {
        lines.extend(message.stack.iter().map(stack_frame));
    }
    if let Some(rows) = tree {
        lines.extend(rows.iter().map(|row| {
            object::row_view(row, move |toolbox: &mut Toolbox, node: NodeId| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.console.toggle_object(&live, id, Some(node));
                }
            })
        }));
    }
    let objects = message.objects.clone();
    let copy_text = message.body.text().to_owned();
    let line = container(column_of(lines).fill_width())
        .padding(Inset::xy(Space::SNUG, 2.0))
        .background(row_tint(message))
        .fill_width();
    context_area(line, move || {
        let mut items = vec![menu_item(tr!("devtools.console.copy-message")).on_press({
            let copy_text = copy_text.clone();
            move || rikka_ui::clipboard::set_text(&copy_text)
        })];
        if let Some(Grip::Object(object)) = objects.first() {
            let actor = object.actor.clone();
            items.push(
                menu_item(tr!("devtools.console.store-global"))
                    .on_press(move |toolbox: &mut Toolbox| toolbox.store_global(&actor)),
            );
            if object.preview_kind() == Some("DOMNode") {
                let actor = object.actor.clone();
                items.push(
                    menu_item(tr!("devtools.console.reveal-node"))
                        .on_press(move |toolbox: &mut Toolbox| toolbox.reveal_node(&actor)),
                );
            }
        }
        items.push(menu_separator());
        items.push(
            menu_item(tr!("devtools.console.clear"))
                .on_press(|toolbox: &mut Toolbox| toolbox.console.clear()),
        );
        items
    })
    .any()
}

fn stack_frame(frame: &StackFrame) -> Element {
    let name = frame
        .function_name
        .clone()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "<anonymous>".to_owned());
    let location = crate::console::Location {
        url: frame.filename.clone(),
        line: frame.line_number,
        column: frame.column_number,
        source: frame.source_id.clone(),
    };
    row_of([
        spacer().width(36.0).any(),
        code(name)
            .color(theme().syntax().color(rikka_theme::Token::Function))
            .any(),
        location_link(&location),
    ])
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .any()
}

fn table_view(grip: &Grip) -> Element {
    let Some(object) = grip.object() else {
        return spacer().any();
    };
    let rows = object
        .raw
        .get("ownProperties")
        .or_else(|| object.preview_field("ownProperties"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut columns: Vec<String> = Vec::new();
    let mut cells: Vec<(String, Vec<(String, Grip)>)> = Vec::new();
    for (index, descriptor) in &rows {
        let value = descriptor
            .get("value")
            .map(Grip::from_value)
            .unwrap_or(Grip::Undefined);
        let mut row: Vec<(String, Grip)> = Vec::new();
        match &value {
            Grip::Object(inner) => {
                let properties = inner
                    .preview_field("ownProperties")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                let items = inner
                    .preview_field("items")
                    .and_then(Value::as_array)
                    .cloned();
                match items {
                    Some(items) => {
                        for (at, item) in items.iter().enumerate() {
                            row.push((at.to_string(), Grip::from_value(item)));
                        }
                    }
                    None => {
                        for (name, property) in properties {
                            row.push((
                                name,
                                property
                                    .get("value")
                                    .map(Grip::from_value)
                                    .unwrap_or(Grip::Undefined),
                            ));
                        }
                    }
                }
            }
            primitive => row.push(("Values".to_owned(), primitive.clone())),
        }
        for (name, _) in &row {
            if !columns.contains(name) {
                columns.push(name.clone());
            }
        }
        cells.push((index.clone(), row));
    }
    let portion = 1.0 / (columns.len() + 1) as f32;
    let mut specs = vec![crate::widgets::table::Column::new(
        tr!("devtools.console.index"),
        portion,
    )];
    specs.extend(
        columns
            .iter()
            .map(|name| crate::widgets::table::Column::new(Label::from(name.clone()), portion)),
    );
    let mut lines = vec![crate::widgets::table::plain_header(&specs)];
    for (index, row) in cells {
        let mut contents = vec![code(index).any()];
        for column in &columns {
            let value = row
                .iter()
                .find(|(name, _)| name == column)
                .map(|(_, grip)| grip.clone());
            contents.push(match value {
                Some(grip) => reps::render(&grip, Mode::Tiny).view().no_wrap().any(),
                None => spacer().any(),
            });
        }
        lines.push(crate::widgets::table::cells(&specs, contents));
    }
    container(column_of(lines).fill_width())
        .border(1.0, palette().outline)
        .padding(Inset::xy(0.0, 0.0))
        .margin(Inset::edges(
            Space::TIGHT.px(),
            0.0,
            Space::TIGHT.px(),
            36.0,
        ))
        .fill_width()
        .any()
}

fn input(panel: &ConsolePanel) -> Element {
    let completion = (*panel.completion).clone();
    let eager = (*panel.eager).clone();
    let _ = *panel.focus;
    let editor = text_editor(&panel.input)
        .code(true)
        .language(rikka_syntax::Language::named("javascript"))
        .gutter(false)
        .fits_text(INPUT_LINES)
        .placeholder(tr!("devtools.console.input"))
        .claims_focus(true)
        .on_change(|toolbox: &mut Toolbox| {
            let Some(live) = toolbox.live().cloned() else {
                return;
            };
            let selected = toolbox.inspector.selected_actor();
            let frame = toolbox.debugger.selected_frame_actor();
            toolbox.console.input_changed(&live, selected, frame);
        })
        .on_key(|toolbox: &mut Toolbox, key: Key, modifiers: Modifiers| {
            input_key(toolbox, key, modifiers)
        })
        .grow(1.0)
        .min_width(0.0);
    let completions = completion
        .filter(|completion| !completion.matches.is_empty())
        .map(|completion| {
            let start = completion
                .at
                .saturating_sub(COMPLETIONS / 2)
                .min(completion.matches.len().saturating_sub(COMPLETIONS));
            let rows = completion
                .matches
                .iter()
                .enumerate()
                .skip(start)
                .take(COMPLETIONS)
                .map(|(at, candidate)| {
                    let chosen = at == completion.at;
                    container(code(candidate.clone()))
                        .padding(Inset::xy(Space::SNUG, 2.0))
                        .background(match chosen {
                            true => palette().selection.with_alpha(0.4),
                            false => Color::rgba(0.0, 0.0, 0.0, 0.0),
                        })
                        .fill_width()
                        .any()
                });
            motion::unfold(
                "completion",
                container(column_of(rows).fill_width())
                    .background(palette().surface)
                    .border(1.0, palette().outline)
                    .radius(Corner::Item)
                    .max_width(360.0),
            )
        });
    let preview = eager.map(|eager| {
        container(eager.view().no_wrap().faint())
            .padding(Inset::xy(Space::NORMAL, 0.0))
            .fill_width()
            .any()
    });
    column_of(
        [
            completions,
            Some(
                row_of([
                    container(
                        icon(MaterialSymbol::CHEVRON_RIGHT)
                            .extent(Length::px(14.0))
                            .color(palette().accent),
                    )
                    .padding(Inset::edges(6.0, 0.0, 0.0, Space::SNUG.px()))
                    .any(),
                    editor.any(),
                ])
                .align_items(Align::Start)
                .fill_width()
                .any(),
            ),
            preview,
        ]
        .into_iter()
        .flatten(),
    )
    .fill_width()
    .any()
}

fn input_key(toolbox: &mut Toolbox, key: Key, modifiers: Modifiers) -> bool {
    let console = &mut toolbox.console;
    match key {
        Key::Enter if !modifiers.shift => {
            if console.completion.is_some() && console.accept_completion() {
                return true;
            }
            let Some(live) = toolbox.live().cloned() else {
                return true;
            };
            let selected = toolbox.inspector.selected_actor();
            let frame = toolbox.debugger.selected_frame_actor();
            toolbox.console.evaluate_input(&live, selected, frame);
            true
        }
        Key::Tab if console.completion.is_some() => console.accept_completion(),
        Key::ArrowDown if console.completion.is_some() => console.move_completion(true),
        Key::ArrowUp if console.completion.is_some() => console.move_completion(false),
        Key::ArrowUp if console.input.caret_line_column().0 == 0 => console.walk_history(true),
        Key::ArrowDown if console.input.caret_line_column().0 + 1 >= console.input.line_count() => {
            console.walk_history(false)
        }
        Key::Escape => console.dismiss_completion(),
        Key::Char('l') if modifiers.control => {
            console.clear();
            true
        }
        _ => false,
    }
}
