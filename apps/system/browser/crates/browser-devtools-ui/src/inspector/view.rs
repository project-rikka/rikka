use std::sync::Arc;

use browser_devtools::{
    ActorId, CDATA_SECTION_NODE, COMMENT_NODE, DOCUMENT_FRAGMENT_NODE, DOCUMENT_NODE,
    DOCUMENT_TYPE_NODE, NodeForm, PROCESSING_INSTRUCTION_NODE, TEXT_NODE,
};
use rikka_app::prelude::*;
use rikka_theme::Token;
use rikka_ui::hash_of;

use crate::inspector::markup::{MarkupRow, RowKind, is_void};
use crate::inspector::{Copy, Edit, EditRequest, InspectorPanel, PSEUDO_CLASSES, Sidebar};
use crate::toolbox::Toolbox;
use crate::widgets::{CODE_SIZE, ROW, code, glyph, layered, sidebar_tabs, tree};

const BREADCRUMBS: usize = 6;
const MAX_ATTRIBUTE: usize = 120;

pub(crate) fn view(toolbox: &Toolbox) -> Element {
    let panel = &toolbox.inspector;
    let axis = match toolbox.placement() {
        crate::dock::Placement::Right | crate::dock::Placement::Left => Axis::Vertical,
        _ => Axis::Horizontal,
    };
    let markup = column_of([
        search_bar(panel),
        component(|toolbox: &Toolbox| toolbox, markup_tree).fill(),
        component(|toolbox: &Toolbox| &toolbox.inspector, listeners),
        component(|toolbox: &Toolbox| &toolbox.inspector, breadcrumbs),
    ])
    .fill()
    .any();
    let sidebar = component(|toolbox: &Toolbox| toolbox, sidebar);
    let body = split(axis, *panel.sidebar_ratio, markup, sidebar)
        .on_resize(|toolbox: &mut Toolbox, ratio: f32| toolbox.inspector.sidebar_ratio.set(ratio))
        .fill()
        .any();
    let overlays = edit_sheet(panel);
    layered(body, overlays)
}

fn search_bar(panel: &InspectorPanel) -> Element {
    let results = panel.results.len();
    let counter = (results > 0).then(|| {
        text(format!("{} / {}", *panel.result_at + 1, results))
            .caption()
            .muted()
            .tabular()
            .no_wrap()
            .any()
    });
    crate::widgets::bar(
        [
            Some(
                search_field(&panel.search)
                    .placeholder(tr!("devtools.inspector.search"))
                    .control_size(ControlSize::Small)
                    .on_change(|toolbox: &mut Toolbox| toolbox.inspector.search_changed())
                    .on_submit(|toolbox: &mut Toolbox| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.inspector.search(&live);
                        }
                    })
                    .grow(1.0)
                    .min_width(0.0)
                    .any(),
            ),
            counter,
        ]
        .into_iter()
        .flatten(),
    )
}

fn markup_tree(toolbox: &Toolbox) -> Element {
    let panel = &toolbox.inspector;
    let markup = Arc::clone(&panel.markup);
    if markup.root().is_none() {
        return container(spinner().extent(Length::px(18.0)))
            .center()
            .fill()
            .any();
    }
    let rows: Arc<Vec<MarkupRow>> = Arc::new(markup.rows());
    let selected = (*panel.selected).clone();
    let hovered = (*panel.hovered).clone();
    let at = selected.as_ref().and_then(|selected| {
        rows.iter()
            .position(|row| row.node == *selected && row.kind == RowKind::Open)
    });
    let count = rows.len();
    let named = Arc::clone(&rows);
    let keyed = Arc::clone(&rows);
    let focused = Arc::clone(&rows);
    let cells = Arc::clone(&rows);
    lazy_column(count, move |slot| {
        let row = &cells[slot.index];
        markup_row(
            &markup,
            row,
            selected.as_ref() == Some(&row.node) && row.kind == RowKind::Open,
            hovered.as_ref() == Some(&row.node),
        )
    })
    .uniform(ROW)
    .selected(at)
    .focus(at)
    .named(move |index| {
        let row = &named[index];
        hash_of((
            row.node.as_str(),
            row.kind == RowKind::Close,
            matches!(row.kind, RowKind::More { before: true }),
        ))
    })
    .on_focus(move |toolbox: &mut Toolbox, index: usize, _: Modifiers| {
        let Some(row) = focused.get(index) else {
            return;
        };
        if let Some(live) = toolbox.live().cloned() {
            toolbox.inspector.select_actor(&live, &row.node, false);
        }
    })
    .on_key(
        move |toolbox: &mut Toolbox, key: Key, modifiers: Modifiers, focus: Option<usize>| {
            let Some(row) = focus.and_then(|focus| keyed.get(focus)) else {
                return false;
            };
            key_pressed(toolbox, row, key, modifiers)
        },
    )
    .padding(Inset::xy(Space::TIGHT, Space::TIGHT))
    .fill()
    .any()
}

fn key_pressed(toolbox: &mut Toolbox, row: &MarkupRow, key: Key, modifiers: Modifiers) -> bool {
    let Some(live) = toolbox.live().cloned() else {
        return false;
    };
    let node = row.node.clone();
    let panel = &mut toolbox.inspector;
    match key {
        Key::ArrowRight if row.expandable && !row.expanded => panel.expand(&live, &node),
        Key::ArrowLeft if row.expanded => panel.toggle(&live, &node),
        Key::ArrowLeft => {
            let parent = panel
                .markup
                .node(&node)
                .and_then(|form| form.parent.clone());
            match parent {
                Some(parent) => panel.select_actor(&live, &parent, false),
                None => return false,
            }
        }
        Key::Delete | Key::Backspace => panel.delete_node(&live, &node),
        Key::Char('h') if !modifiers.control => panel.hide_node(&node),
        Key::Enter => panel.begin_edit(&live, EditRequest::Attributes(node)),
        Key::F(2) => panel.begin_edit(&live, EditRequest::Html(node)),
        Key::Char('*') => panel.expand_all(&live, &node),
        Key::Char('c') if modifiers.control => panel.copy(&live, &node, Copy::OuterHtml),
        _ => return false,
    }
    true
}

fn markup_row(
    markup: &crate::inspector::Markup,
    row: &MarkupRow,
    selected: bool,
    hovered: bool,
) -> Element {
    let node = row.node.clone();
    let content = match (row.kind, markup.node(&row.node)) {
        (RowKind::More { before }, _) => {
            let parent = row.node.clone();
            button(text(tr!("devtools.inspector.show-more")).caption())
                .ghost()
                .small()
                .on_press(move |toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.inspector.load_more(&live, &parent, before);
                    }
                })
                .any()
        }
        (RowKind::Close, Some(form)) => closing_tag(form).any(),
        (RowKind::Open, Some(form)) => opening(markup, form, row.expanded).any(),
        (_, None) => spacer().any(),
    };
    let twisty = row.expandable.then(|| {
        let toggled = row.node.clone();
        tree::twisty(row.expanded)
            .on_press(move |toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.toggle(&live, &toggled);
                }
            })
            .any()
    });
    let badges = match (row.kind, markup.node(&row.node)) {
        (RowKind::Open, Some(form)) => badges(form),
        _ => Vec::new(),
    };
    let line = row_of(std::iter::once(content).chain(badges))
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .min_width(0.0);
    let background = match (selected, hovered) {
        (true, _) => palette().selection.with_alpha(0.35),
        (false, true) => palette().surface_variant,
        _ => Color::rgba(0.0, 0.0, 0.0, 0.0),
    };
    let hovered_node = node.clone();
    let edited = node.clone();
    let menu_node = node.clone();
    let is_text = markup
        .node(&row.node)
        .is_some_and(|form| form.node_type == TEXT_NODE || form.node_type == COMMENT_NODE);
    let body = container(tree::row(row.depth, twisty, line.any()))
        .background(background)
        .radius(Corner::Item)
        .on_hover(move |toolbox: &mut Toolbox, hovering: bool| {
            let target = hovering.then(|| hovered_node.clone());
            toolbox.highlight_node(target.as_ref());
            skip_view();
        })
        .on_press(move |toolbox: &mut Toolbox| {
            let Some(live) = toolbox.live().cloned() else {
                return;
            };
            toolbox.inspector.select_actor(&live, &edited, false);
        })
        .height(ROW)
        .fill_width();
    let double = node.clone();
    let editable =
        container(body).on_chord(Key::F(2), Modifiers::NONE, move |toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                let request = match is_text {
                    true => EditRequest::Text(double.clone()),
                    false => EditRequest::Html(double.clone()),
                };
                toolbox.inspector.begin_edit(&live, request);
            }
        });
    context_area(editable, move || node_menu(&menu_node, is_text)).any()
}

fn tag_spans(parts: &[(String, Token)]) -> RichText {
    let syntax = theme().syntax();
    let mut content = String::new();
    let mut spans = Vec::new();
    for (part, token) in parts {
        let start = content.len();
        content.push_str(part);
        spans.push(TextSpan::new(start..content.len()).color(syntax.color(*token)));
    }
    rich_text(content)
        .spans(spans)
        .family(Family::Monospace)
        .text_size(CODE_SIZE)
        .no_wrap()
}

fn clipped(value: &str) -> String {
    match value.char_indices().nth(MAX_ATTRIBUTE) {
        Some((at, _)) => format!("{}…", &value[..at]),
        None => value.to_owned(),
    }
}

fn opening(markup: &crate::inspector::Markup, form: &NodeForm, expanded: bool) -> RichText {
    let mut parts: Vec<(String, Token)> = Vec::new();
    match form.node_type {
        TEXT_NODE | CDATA_SECTION_NODE => {
            let value = form.node_value.clone().unwrap_or_default();
            parts.push((clipped(value.trim()), Token::Variable));
        }
        COMMENT_NODE => {
            let value = form.node_value.clone().unwrap_or_default();
            parts.push((format!("<!--{}-->", clipped(&value)), Token::Comment));
        }
        DOCUMENT_TYPE_NODE => {
            let mut doctype = format!("<!DOCTYPE {}", form.name.clone().unwrap_or_default());
            if let Some(public) = form.public_id.as_deref().filter(|id| !id.is_empty()) {
                doctype.push_str(&format!(" PUBLIC \"{public}\""));
            }
            if let Some(system) = form.system_id.as_deref().filter(|id| !id.is_empty()) {
                doctype.push_str(&format!(" \"{system}\""));
            }
            doctype.push('>');
            parts.push((doctype, Token::Comment));
        }
        PROCESSING_INSTRUCTION_NODE => {
            parts.push((
                format!(
                    "<?{} {}?>",
                    form.node_name,
                    form.node_value.clone().unwrap_or_default()
                ),
                Token::Comment,
            ));
        }
        DOCUMENT_NODE => parts.push(("#document".to_owned(), Token::Comment)),
        DOCUMENT_FRAGMENT_NODE if form.is_shadow_root => {
            parts.push((
                format!(
                    "#shadow-root ({})",
                    form.shadow_root_mode.clone().unwrap_or_default()
                ),
                Token::Comment,
            ));
        }
        DOCUMENT_FRAGMENT_NODE => parts.push(("#document-fragment".to_owned(), Token::Comment)),
        _ if form.is_pseudo_element => parts.push((form.display_name.clone(), Token::Tag)),
        _ => {
            let tag = form.tag();
            parts.push(("<".to_owned(), Token::Punctuation));
            parts.push((tag.clone(), Token::Tag));
            for attribute in &form.attrs {
                parts.push((" ".to_owned(), Token::Punctuation));
                parts.push((attribute.name.clone(), Token::Attribute));
                parts.push(("=\"".to_owned(), Token::Punctuation));
                parts.push((clipped(&attribute.value), Token::String));
                parts.push(("\"".to_owned(), Token::Punctuation));
            }
            parts.push((">".to_owned(), Token::Punctuation));
            if let Some(inline) = form.inline_text_child.as_ref() {
                let value = markup
                    .node(&inline.actor)
                    .and_then(|inline| inline.node_value.clone())
                    .or_else(|| inline.node_value.clone())
                    .unwrap_or_default();
                parts.push((clipped(&value), Token::Variable));
                parts.push((format!("</{tag}>"), Token::Tag));
            } else if form.num_children > 0 && !expanded && !is_void(form) {
                parts.push(("…".to_owned(), Token::Comment));
                parts.push((format!("</{tag}>"), Token::Tag));
            } else if form.num_children == 0 && !is_void(form) && form.is_in_html_document {
                parts.push((format!("</{tag}>"), Token::Tag));
            }
        }
    }
    tag_spans(&parts)
}

fn closing_tag(form: &NodeForm) -> RichText {
    tag_spans(&[(format!("</{}>", form.tag()), Token::Tag)])
}

fn badge_chip(label: &str, tint: Color) -> Element {
    container(text(label.to_owned()).caption().no_wrap().color(tint))
        .padding(Inset::xy(5.0, 0.0))
        .border(1.0, tint.with_alpha(0.5))
        .radius(Corner::Item)
        .any()
}

fn badges(form: &NodeForm) -> Vec<Element> {
    let mut badges = Vec::new();
    if form.has_event_listeners {
        let node = form.actor.clone();
        badges.push(
            container(badge_chip("event", palette().text_muted))
                .on_press(move |toolbox: &mut Toolbox| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.inspector.show_listeners(&live, &node);
                    }
                })
                .any(),
        );
    }
    match form.display_type.as_deref() {
        Some("flex" | "inline-flex") => badges.push(badge_chip("flex", palette().accent)),
        Some("grid" | "inline-grid") => badges.push(badge_chip("grid", palette().accent)),
        Some("subgrid") => badges.push(badge_chip("subgrid", palette().accent)),
        _ => {}
    }
    if form.is_scrollable {
        badges.push(badge_chip("scroll", palette().text_muted));
    }
    if form.causes_overflow {
        badges.push(badge_chip("overflow", palette().danger));
    }
    if form
        .container_type
        .as_deref()
        .is_some_and(|kind| kind != "normal")
    {
        badges.push(badge_chip("container", palette().text_muted));
    }
    if form.custom_element_location.is_some() {
        badges.push(badge_chip("custom…", palette().text_muted));
    }
    if !form.is_displayed && form.is_element() {
        badges.push(badge_chip("none", palette().text_muted));
    }
    badges
}

fn node_menu(node: &ActorId, is_text: bool) -> Vec<MenuItem> {
    let copy = |label: Label, what: Copy, node: ActorId| {
        menu_item(label).on_press(move |toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.inspector.copy(&live, &node, what);
            }
        })
    };
    let edit = |label: Label, request: EditRequest| {
        menu_item(label).on_press(move |toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.inspector.begin_edit(&live, request.clone());
            }
        })
    };
    let action = |label: Label, node: ActorId, run: fn(&mut Toolbox, &ActorId)| {
        menu_item(label).on_press(move |toolbox: &mut Toolbox| run(toolbox, &node))
    };
    let mut items = vec![
        edit(
            tr!("devtools.inspector.edit-html"),
            EditRequest::Html(node.clone()),
        )
        .shortcut("F2"),
    ];
    if is_text {
        items.push(edit(
            tr!("devtools.inspector.edit-text"),
            EditRequest::Text(node.clone()),
        ));
    } else {
        items.push(
            edit(
                tr!("devtools.inspector.edit-attributes"),
                EditRequest::Attributes(node.clone()),
            )
            .shortcut("Enter"),
        );
        items.push(edit(
            tr!("devtools.inspector.create-node"),
            EditRequest::Insert(node.clone()),
        ));
    }
    items.extend([
        action(
            tr!("devtools.inspector.duplicate"),
            node.clone(),
            |toolbox, node| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.duplicate_node(&live, node);
                }
            },
        ),
        action(
            tr!("devtools.inspector.delete"),
            node.clone(),
            |toolbox, node| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.delete_node(&live, node);
                }
            },
        )
        .shortcut("Delete"),
        action(
            tr!("devtools.inspector.hide"),
            node.clone(),
            |toolbox, node| toolbox.inspector.hide_node(node),
        )
        .shortcut("H"),
        menu_separator(),
        menu_item(tr!("devtools.inspector.copy"))
            .submenu(true)
            .items([
                copy(
                    tr!("devtools.inspector.copy-inner"),
                    Copy::InnerHtml,
                    node.clone(),
                ),
                copy(
                    tr!("devtools.inspector.copy-outer"),
                    Copy::OuterHtml,
                    node.clone(),
                )
                .shortcut("Ctrl+C"),
                copy(
                    tr!("devtools.inspector.copy-selector"),
                    Copy::Selector,
                    node.clone(),
                ),
                copy(
                    tr!("devtools.inspector.copy-path"),
                    Copy::CssPath,
                    node.clone(),
                ),
                copy(
                    tr!("devtools.inspector.copy-xpath"),
                    Copy::XPath,
                    node.clone(),
                ),
            ]),
        menu_item(tr!("devtools.inspector.pseudo"))
            .submenu(true)
            .items(PSEUDO_CLASSES.iter().map(|pseudo| {
                let node = node.clone();
                menu_item(*pseudo).on_press(move |toolbox: &mut Toolbox| {
                    let Some(live) = toolbox.live().cloned() else {
                        return;
                    };
                    toolbox.inspector.select_actor(&live, &node, false);
                    toolbox.inspector.toggle_pseudo_class(&live, pseudo);
                })
            })),
        menu_separator(),
        action(
            tr!("devtools.inspector.expand-all"),
            node.clone(),
            |toolbox, node| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.expand_all(&live, node);
                }
            },
        )
        .shortcut("*"),
        action(
            tr!("devtools.inspector.collapse-all"),
            node.clone(),
            |toolbox, node| toolbox.inspector.collapse_all(node),
        ),
        action(
            tr!("devtools.inspector.scroll-into-view"),
            node.clone(),
            |toolbox, node| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.scroll_into_view(&live, node);
                }
            },
        ),
        action(
            tr!("devtools.inspector.screenshot-node"),
            node.clone(),
            |toolbox, node| {
                let Some(live) = toolbox.live().cloned() else {
                    return;
                };
                let request = toolbox.inspector.screenshot_node(node);
                toolbox.take_screenshot(&live, request);
            },
        ),
        menu_separator(),
        action(
            tr!("devtools.inspector.use-in-console"),
            node.clone(),
            |toolbox, node| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.select_actor(&live, node, false);
                }
                toolbox.evaluate_in_console("temp0 = $0");
            },
        ),
        action(
            tr!("devtools.inspector.dom-properties"),
            node.clone(),
            |toolbox, node| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.select_actor(&live, node, false);
                }
                toolbox.evaluate_in_console("$0");
            },
        ),
    ]);
    items
}

fn listeners(panel: &InspectorPanel) -> Element {
    let Some((node, listeners)) = panel.listeners.as_ref() else {
        return spacer().height(0.0).any();
    };
    let label = panel.markup.search_label(node);
    let rows = listeners.iter().map(|listener| {
        let source = listener.source_actor.clone();
        let origin = listener.origin.clone();
        let (line, column) = origin_position(&origin);
        let enabled = listener.enabled;
        let id = listener.event_listener_info_id.clone();
        let node = node.clone();
        row_of([
            checkbox(enabled)
                .on_toggle(move |toolbox: &mut Toolbox, on: bool| {
                    let (Some(live), Some(id)) = (toolbox.live().cloned(), id.clone()) else {
                        return;
                    };
                    if let Some(walker) = toolbox.inspector.walker_for(&node) {
                        live.run(
                            walker.node(&node).set_event_listener_enabled(&id, on),
                            |_, ()| {},
                        );
                    }
                })
                .any(),
            code(listener.kind.clone()).bold().any(),
            text(match listener.capturing {
                true => tr!("devtools.inspector.capturing"),
                false => tr!("devtools.inspector.bubbling"),
            })
            .caption()
            .muted()
            .any(),
            button(text(crate::widgets::short_url(&origin)).caption().no_wrap())
                .ghost()
                .small()
                .on_press(move |toolbox: &mut Toolbox| match &source {
                    Some(source) => toolbox.reveal_source_actor(source, line, column),
                    None => toolbox.reveal_source(&origin, line, column),
                })
                .min_width(0.0)
                .any(),
        ])
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .any()
    });
    container(
        column_of(
            std::iter::once(
                row_of([
                    text(tr!(
                        "devtools.inspector.listeners",
                        element = label.as_str()
                    ))
                    .caption()
                    .semibold()
                    .grow(1.0)
                    .any(),
                    glyph(MaterialSymbol::CLOSE)
                        .on_press(|toolbox: &mut Toolbox| toolbox.inspector.listeners.set(None))
                        .tooltip(tr!("devtools.toolbox.dismiss")),
                ])
                .align_items(Align::Center)
                .any(),
            )
            .chain(rows),
        )
        .gap(Space::TIGHT),
    )
    .padding(Space::SNUG)
    .background(palette().surface)
    .max_height(220.0)
    .fill_width()
    .any()
}

fn origin_position(origin: &str) -> (u32, u32) {
    let mut parts = origin.rsplitn(3, ':');
    let column = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
    let line = parts.next().and_then(|part| part.parse().ok()).unwrap_or(1);
    (line, column)
}

fn breadcrumbs(panel: &InspectorPanel) -> Element {
    let Some(selected) = (*panel.selected).clone() else {
        return spacer().height(0.0).any();
    };
    let mut path = panel.markup.ancestors(&selected);
    path.reverse();
    path.push(selected.clone());
    let path: Vec<ActorId> = path
        .into_iter()
        .filter(|actor| panel.markup.node(actor).is_some_and(NodeForm::is_element))
        .collect();
    let skip = path.len().saturating_sub(BREADCRUMBS);
    let crumbs = path.into_iter().skip(skip).map(|actor| {
        let label = panel.markup.search_label(&actor);
        let current = actor == selected;
        let chosen = actor.clone();
        button(code(label).color(match current {
            true => palette().accent,
            false => palette().text,
        }))
        .ghost()
        .small()
        .focusless()
        .on_press(move |toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.inspector.select_actor(&live, &chosen, true);
            }
        })
        .any()
    });
    container(lazy_row_of(crumbs.collect()))
        .height(26.0)
        .fill_width()
        .background(palette().surface)
        .any()
}

fn lazy_row_of(crumbs: Vec<Element>) -> Element {
    scrollable(
        row_of(crumbs)
            .gap(2.0)
            .align_items(Align::Center)
            .padding(Inset::xy(Space::TIGHT, Space::NONE)),
    )
    .fill()
    .any()
}

fn sidebar(toolbox: &Toolbox) -> Element {
    let panel = &toolbox.inspector;
    let tabs = [
        (Sidebar::Rules, tr!("devtools.inspector.rules")),
        (Sidebar::Layout, tr!("devtools.inspector.layout")),
        (Sidebar::Computed, tr!("devtools.inspector.computed")),
        (Sidebar::Changes, tr!("devtools.inspector.changes")),
        (Sidebar::Fonts, tr!("devtools.inspector.fonts")),
        (Sidebar::Animations, tr!("devtools.inspector.animations")),
    ];
    let content = match *panel.sidebar {
        Sidebar::Rules => component(|toolbox: &Toolbox| toolbox, crate::inspector::rules::view),
        Sidebar::Layout => component(|toolbox: &Toolbox| toolbox, crate::inspector::layout::view),
        Sidebar::Computed => component(
            |toolbox: &Toolbox| toolbox,
            crate::inspector::computed::view,
        ),
        Sidebar::Changes => component(|toolbox: &Toolbox| toolbox, crate::inspector::changes::view),
        Sidebar::Fonts => component(|toolbox: &Toolbox| toolbox, crate::inspector::fonts::view),
        Sidebar::Animations => component(
            |toolbox: &Toolbox| toolbox,
            crate::inspector::animations::view,
        ),
    };
    column_of([
        sidebar_tabs(
            &tabs,
            *panel.sidebar,
            |toolbox: &mut Toolbox, tab: Sidebar| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.set_sidebar(&live, tab);
                }
            },
        ),
        rule().any(),
        motion::swap(("sidebar", *panel.sidebar as u8), content.fill()),
    ])
    .fill()
    .any()
}

fn edit_sheet(panel: &InspectorPanel) -> Vec<Element> {
    let Some(edit) = panel.edit.as_ref() else {
        return Vec::new();
    };
    let (title, multiline) = match edit {
        Edit::Attributes { .. } => (tr!("devtools.inspector.edit-attributes"), false),
        Edit::Text { .. } => (tr!("devtools.inspector.edit-text"), true),
        Edit::Html { .. } => (tr!("devtools.inspector.edit-html"), true),
        Edit::Insert { .. } => (tr!("devtools.inspector.create-node"), true),
        Edit::Declaration { .. } | Edit::Selector { .. } | Edit::Class { .. } => return Vec::new(),
    };
    let document = edit.document();
    let body = match multiline {
        true => text_editor(document)
            .language(rikka_syntax::Language::named("html"))
            .autofocus(true)
            .gutter(false)
            .wrap(true)
            .height(220.0)
            .fill_width()
            .any(),
        false => text_field(document)
            .autofocus(true)
            .on_submit(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.commit_edit(&live);
                }
            })
            .fill_width()
            .any(),
    };
    dialog(title, body)
        .width(560.0)
        .keyed("devtools-edit")
        .cancel(tr!("devtools.common.cancel"), |toolbox: &mut Toolbox| {
            toolbox.inspector.cancel_edit()
        })
        .accept(tr!("devtools.common.save"), |toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.inspector.commit_edit(&live);
            }
        })
        .with_scrim()
}
