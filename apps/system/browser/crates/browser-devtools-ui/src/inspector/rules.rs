use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use browser_devtools::{
    ActorId, AppliedStyle, Declaration, PropertyChange, RuleForm, StyleSheetForm,
};
use rikka_app::prelude::*;
use rikka_theme::Token;
use serde_json::Value;

use crate::inspector::{DeclarationField, Edit, InspectorPanel, PSEUDO_CLASSES, rewrite};
use crate::live::Live;
use crate::toolbox::Toolbox;
use crate::widgets::{CODE_SIZE, GLYPH, code, empty, glyph, toggle};

const INHERITED: [&str; 40] = [
    "azimuth",
    "border-collapse",
    "border-spacing",
    "caption-side",
    "color",
    "color-scheme",
    "cursor",
    "direction",
    "empty-cells",
    "font",
    "font-family",
    "font-feature-settings",
    "font-kerning",
    "font-size",
    "font-size-adjust",
    "font-stretch",
    "font-style",
    "font-variant",
    "font-weight",
    "hyphens",
    "letter-spacing",
    "line-height",
    "list-style",
    "list-style-image",
    "list-style-position",
    "list-style-type",
    "orphans",
    "overflow-wrap",
    "quotes",
    "tab-size",
    "text-align",
    "text-indent",
    "text-shadow",
    "text-transform",
    "visibility",
    "white-space",
    "widows",
    "word-break",
    "word-spacing",
    "writing-mode",
];

pub(crate) fn is_inherited(name: &str) -> bool {
    name.starts_with("--") || INHERITED.contains(&name) || name.starts_with("text-decoration-skip")
}

pub(crate) fn overridden(applied: &[AppliedStyle]) -> HashSet<(ActorId, usize)> {
    let mut overridden = HashSet::new();
    let usable = |declaration: &Declaration| declaration.is_enabled() && declaration.is_valid;
    let own: Vec<&AppliedStyle> = applied
        .iter()
        .filter(|entry| entry.inherited.is_none() && entry.pseudo_element.is_none())
        .collect();
    let mut own_winner: HashMap<&str, (ActorId, usize, bool)> = HashMap::new();
    for entry in &own {
        for (index, declaration) in entry.rule.declarations.iter().enumerate() {
            if !usable(declaration) {
                continue;
            }
            let important = declaration.is_important();
            match own_winner.get(declaration.name.as_str()) {
                Some((_, _, true)) => {
                    overridden.insert((entry.rule.actor.clone(), index));
                }
                Some((rule, at, false)) if important => {
                    overridden.insert((rule.clone(), *at));
                    own_winner.insert(&declaration.name, (entry.rule.actor.clone(), index, true));
                }
                Some(_) => {
                    overridden.insert((entry.rule.actor.clone(), index));
                }
                None => {
                    own_winner.insert(
                        &declaration.name,
                        (entry.rule.actor.clone(), index, important),
                    );
                }
            }
        }
    }
    let mut inherited_winner: HashMap<&str, (Option<ActorId>, ActorId, usize, bool)> =
        HashMap::new();
    for entry in applied
        .iter()
        .filter(|entry| entry.inherited.is_some() && entry.pseudo_element.is_none())
    {
        for (index, declaration) in entry.rule.declarations.iter().enumerate() {
            if !usable(declaration) || !is_inherited(&declaration.name) {
                continue;
            }
            if own_winner.contains_key(declaration.name.as_str()) {
                overridden.insert((entry.rule.actor.clone(), index));
                continue;
            }
            let important = declaration.is_important();
            match inherited_winner.get(declaration.name.as_str()) {
                Some((level, rule, at, was_important))
                    if *level == entry.inherited && important && !was_important =>
                {
                    overridden.insert((rule.clone(), *at));
                    inherited_winner.insert(
                        &declaration.name,
                        (
                            entry.inherited.clone(),
                            entry.rule.actor.clone(),
                            index,
                            true,
                        ),
                    );
                }
                Some(_) => {
                    overridden.insert((entry.rule.actor.clone(), index));
                }
                None => {
                    inherited_winner.insert(
                        &declaration.name,
                        (
                            entry.inherited.clone(),
                            entry.rule.actor.clone(),
                            index,
                            important,
                        ),
                    );
                }
            }
        }
    }
    overridden
}

impl InspectorPanel {
    fn rule(&self, actor: &ActorId) -> Option<RuleForm> {
        self.applied
            .iter()
            .map(|entry| &entry.rule)
            .chain(
                self.applied
                    .iter()
                    .filter_map(|entry| entry.keyframes.as_ref()),
            )
            .find(|rule| rule.actor == *actor)
            .cloned()
    }

    pub(crate) fn begin_declaration(
        &mut self,
        rule: &ActorId,
        index: Option<usize>,
        field: DeclarationField,
    ) {
        let declaration = index.and_then(|index| self.rule(rule)?.declarations.get(index).cloned());
        let text = match (&declaration, field) {
            (Some(declaration), DeclarationField::Name) => declaration.name.clone(),
            (Some(declaration), DeclarationField::Value) => match declaration.is_important() {
                true => format!("{} !important", declaration.value),
                false => declaration.value.clone(),
            },
            (None, _) => String::new(),
        };
        let document = TextDocument::new(&text);
        document.select_all();
        self.edit.set(Some(Edit::Declaration {
            rule: rule.clone(),
            index,
            field,
            name: declaration
                .map(|declaration| declaration.name)
                .unwrap_or_default(),
            document,
        }));
    }

    pub(crate) fn begin_selector(&mut self, rule: &ActorId) {
        let Some(form) = self.rule(rule) else {
            return;
        };
        let document = TextDocument::new(form.selectors.join(", "));
        document.select_all();
        self.edit.set(Some(Edit::Selector {
            rule: rule.clone(),
            document,
        }));
    }

    pub(crate) fn begin_class(&mut self) {
        self.edit.set(Some(Edit::Class {
            document: TextDocument::new(""),
        }));
    }

    pub(crate) fn commit_style_edit(&mut self, live: &Live) {
        let Some(edit) = (*self.edit).clone() else {
            return;
        };
        let text = edit.document().text();
        match edit {
            Edit::Declaration {
                rule,
                index,
                field: DeclarationField::Name,
                ..
            } if index.is_none() => {
                let name = text.trim().trim_end_matches(':').trim().to_owned();
                if name.is_empty() {
                    self.edit.set(None);
                    return;
                }
                self.edit.set(Some(Edit::Declaration {
                    rule,
                    index: None,
                    field: DeclarationField::Value,
                    name,
                    document: TextDocument::new(""),
                }));
            }
            Edit::Declaration {
                rule,
                index: None,
                name,
                ..
            } => {
                self.edit.set(None);
                let (value, _) = rewrite::split_value(&text);
                if value.is_empty() {
                    return;
                }
                self.add_declaration(live, &rule, &name, &value);
            }
            Edit::Declaration {
                rule,
                index: Some(index),
                field,
                ..
            } => {
                self.edit.set(None);
                let Some(form) = self.rule(&rule) else {
                    return;
                };
                let Some(declaration) = form.declarations.get(index).cloned() else {
                    return;
                };
                let (name, value, important) = match field {
                    DeclarationField::Name => {
                        let name = text.trim().trim_end_matches(':').trim().to_owned();
                        if name.is_empty() {
                            self.remove_declaration(live, &rule, index);
                            return;
                        }
                        (name, declaration.value.clone(), declaration.is_important())
                    }
                    DeclarationField::Value => {
                        let (value, important) = rewrite::split_value(&text);
                        if value.is_empty() {
                            self.remove_declaration(live, &rule, index);
                            return;
                        }
                        (declaration.name.clone(), value, important)
                    }
                };
                let change = PropertyChange::Set {
                    index,
                    name: name.clone(),
                    value: value.clone(),
                    important,
                };
                let rewritten = rewrite::set(form.text(), &declaration, &name, &value, important);
                self.modify(live, &form, rewritten, vec![change]);
            }
            Edit::Selector { rule, .. } => {
                self.edit.set(None);
                let (Some(node), Some(style)) = ((*self.selected).clone(), self.page_style.clone())
                else {
                    return;
                };
                let selector = text.trim().to_owned();
                if selector.is_empty() {
                    return;
                }
                live.run(
                    style.rule(&rule).modify_selector(&node, &selector),
                    |toolbox: &mut Toolbox, _| {
                        let Some(live) = toolbox.live().cloned() else {
                            return;
                        };
                        toolbox.inspector.refresh_sidebar(&live);
                    },
                );
            }
            Edit::Class { .. } => {
                self.edit.set(None);
                let added: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
                if !added.is_empty() {
                    self.change_classes(live, |classes| {
                        for class in added {
                            if !classes.contains(&class) {
                                classes.push(class);
                            }
                        }
                    });
                }
            }
            Edit::Attributes { .. }
            | Edit::Text { .. }
            | Edit::Html { .. }
            | Edit::Insert { .. } => {}
        }
    }

    fn modify(
        &mut self,
        live: &Live,
        form: &RuleForm,
        rewritten: Option<String>,
        changes: Vec<PropertyChange>,
    ) {
        let Some(style) = self.page_style.clone() else {
            return;
        };
        let rule = style.rule(&form.actor);
        let request = match (form.traits.can_set_rule_text, rewritten) {
            (true, Some(text)) => futures_box(rule.set_text(&text, &changes)),
            _ => futures_box(rule.modify(&changes)),
        };
        live.run(request, |toolbox: &mut Toolbox, _: RuleForm| {
            let Some(live) = toolbox.live().cloned() else {
                return;
            };
            toolbox.inspector.refresh_sidebar(&live);
        });
    }

    pub(crate) fn toggle_declaration(&mut self, live: &Live, rule: &ActorId, index: usize) {
        let Some(form) = self.rule(rule) else {
            return;
        };
        let Some(declaration) = form.declarations.get(index).cloned() else {
            return;
        };
        let enable = !declaration.is_enabled();
        let change = match enable {
            true => PropertyChange::Set {
                index,
                name: declaration.name.clone(),
                value: declaration.value.clone(),
                important: declaration.is_important(),
            },
            false => PropertyChange::Remove {
                index,
                name: declaration.name.clone(),
            },
        };
        let rewritten = rewrite::toggle(form.text(), &declaration, enable);
        if rewritten.is_none() && !form.traits.can_set_rule_text && !enable {
            self.modify(live, &form, None, vec![change]);
            return;
        }
        self.modify(live, &form, rewritten, vec![change]);
    }

    fn remove_declaration(&mut self, live: &Live, rule: &ActorId, index: usize) {
        let Some(form) = self.rule(rule) else {
            return;
        };
        let Some(declaration) = form.declarations.get(index).cloned() else {
            return;
        };
        let rewritten = rewrite::remove(form.text(), &declaration);
        let change = PropertyChange::Remove {
            index,
            name: declaration.name,
        };
        self.modify(live, &form, rewritten, vec![change]);
    }

    fn add_declaration(&mut self, live: &Live, rule: &ActorId, name: &str, value: &str) {
        let Some(form) = self.rule(rule) else {
            return;
        };
        let (value, important) = rewrite::split_value(value);
        let change = PropertyChange::Set {
            index: form.declarations.len(),
            name: name.to_owned(),
            value: value.clone(),
            important,
        };
        let shown = match important {
            true => format!("{value} !important"),
            false => value,
        };
        let rewritten = rewrite::add(form.text(), name, &shown);
        self.modify(live, &form, Some(rewritten), vec![change]);
    }

    pub(crate) fn add_rule(&mut self, live: &Live) {
        let (Some(node), Some(style)) = ((*self.selected).clone(), self.page_style.clone()) else {
            return;
        };
        live.run(
            style.add_rule(&node),
            |toolbox: &mut Toolbox, applied: Vec<AppliedStyle>| {
                let added = applied
                    .iter()
                    .find(|entry| entry.rule.user_added)
                    .map(|entry| entry.rule.actor.clone());
                toolbox.inspector.applied.set(Arc::new(applied));
                if let Some(added) = added {
                    toolbox.inspector.begin_selector(&added);
                }
            },
        );
    }

    pub(crate) fn change_classes(&mut self, live: &Live, change: impl FnOnce(&mut Vec<String>)) {
        let Some(node) = (*self.selected).clone() else {
            return;
        };
        let mut classes: Vec<String> = self
            .markup
            .node(&node)
            .and_then(|form| form.attribute("class"))
            .map(|classes| classes.split_whitespace().map(str::to_owned).collect())
            .unwrap_or_default();
        change(&mut classes);
        let Some(walker) = self.walker_for(&node) else {
            return;
        };
        let value = classes.join(" ");
        live.run(
            walker
                .node(&node)
                .modify_attributes(vec![browser_devtools::AttributeChange {
                    name: "class".into(),
                    value: Some(value),
                }]),
            |_, ()| {},
        );
    }
}

fn futures_box<T: Send + 'static>(
    future: impl std::future::Future<Output = browser_devtools::Result<T>> + Send + 'static,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = browser_devtools::Result<T>> + Send>> {
    Box::pin(future)
}

fn source_label(rule: &RuleForm, sheets: &HashMap<String, StyleSheetForm>) -> Option<String> {
    if rule.is_element_style() {
        return Some(tr!("devtools.rules.inline").to_string());
    }
    let sheet = rule
        .parent_style_sheet
        .as_ref()
        .and_then(|id| sheets.get(id));
    let name = match sheet {
        Some(sheet) if sheet.system => return Some(tr!("devtools.rules.user-agent").to_string()),
        Some(sheet) => sheet.label(tr!("devtools.rules.inline-sheet").as_ref()),
        None => rule.href.as_deref().map(crate::widgets::short_url)?,
    };
    Some(match rule.line {
        Some(line) => format!("{name}:{line}"),
        None => name,
    })
}

fn ancestor_line(ancestor: &Value) -> Option<String> {
    let kind = ancestor.get("type")?.as_str()?;
    let detail = ["value", "conditionText", "containerQuery", "condition"]
        .iter()
        .find_map(|name| ancestor.get(*name).and_then(Value::as_str))
        .unwrap_or_default();
    let name = ancestor
        .get("containerName")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some(
        format!("@{kind} {name} {detail}")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    )
}

pub(crate) fn view(toolbox: &Toolbox) -> Element {
    let panel = &toolbox.inspector;
    let filter = panel.filter.text().to_lowercase();
    let applied = Arc::clone(&panel.applied);
    let sheets = Arc::clone(&panel.sheets);
    let overridden = overridden(&applied);
    let edit = (*panel.edit).clone();
    let header = toolbar(panel);
    if panel.selected_node().is_none_or(|node| !node.is_element()) {
        return column_of([
            header,
            empty(MaterialSymbol::STYLE, tr!("devtools.rules.no-element")),
        ])
        .fill()
        .any();
    }
    let mut cards: Vec<Element> = Vec::new();
    let mut inherited_from: Option<ActorId> = None;
    let mut pseudo_section = false;
    for entry in applied.iter() {
        if entry.inherited.is_some() && entry.inherited != inherited_from {
            inherited_from = entry.inherited.clone();
            let label = entry
                .inherited
                .as_ref()
                .map(|node| panel.markup.search_label(node))
                .unwrap_or_default();
            let node = entry.inherited.clone();
            cards.push(
                container(
                    rich_text(
                        tr!("devtools.rules.inherited", element = label.as_str()).to_string(),
                    )
                    .caption()
                    .muted(),
                )
                .padding(Inset::edges(
                    Space::SNUG,
                    Space::SNUG,
                    Space::TIGHT,
                    Space::SNUG,
                ))
                .on_press(move |toolbox: &mut Toolbox| {
                    if let Some(node) = &node {
                        toolbox.reveal_node(node);
                    }
                })
                .any(),
            );
        }
        if entry.pseudo_element.is_some() && entry.inherited.is_none() && !pseudo_section {
            pseudo_section = true;
            cards.push(crate::widgets::heading(tr!(
                "devtools.rules.pseudo-elements"
            )));
        }
        let visible: Vec<(usize, &Declaration)> = entry
            .rule
            .declarations
            .iter()
            .enumerate()
            .filter(|(_, declaration)| entry.inherited.is_none() || is_inherited(&declaration.name))
            .filter(|(_, declaration)| {
                filter.is_empty()
                    || declaration.name.to_lowercase().contains(&filter)
                    || declaration.value.to_lowercase().contains(&filter)
            })
            .collect();
        if entry.inherited.is_some() && visible.is_empty() {
            continue;
        }
        if !filter.is_empty() && visible.is_empty() {
            continue;
        }
        cards.push(rule_card(
            entry,
            &visible,
            &overridden,
            &sheets,
            edit.as_ref(),
            entry.is_system,
        ));
    }
    if cards.is_empty() {
        cards.push(empty(MaterialSymbol::STYLE, tr!("devtools.rules.no-rules")));
    }
    column_of([
        header,
        scrollable(
            column_of(cards)
                .gap(Space::NONE)
                .padding(Inset::xy(Space::NONE, Space::TIGHT))
                .fill_width(),
        )
        .fill()
        .any(),
    ])
    .fill()
    .any()
}

fn toolbar(panel: &InspectorPanel) -> Element {
    let pseudo = *panel.pseudo;
    let classes = *panel.classes;
    let bar = crate::widgets::bar([
        search_field(&panel.filter)
            .placeholder(tr!("devtools.rules.filter"))
            .control_size(ControlSize::Small)
            .grow(1.0)
            .min_width(0.0)
            .any(),
        toggle(MaterialSymbol::ARROW_SELECTOR_TOOL, pseudo)
            .on_press(|toolbox: &mut Toolbox| {
                let shown = !*toolbox.inspector.pseudo;
                toolbox.inspector.pseudo.set(shown);
            })
            .tooltip(tr!("devtools.rules.pseudo")),
        toggle(MaterialSymbol::LABEL, classes)
            .on_press(|toolbox: &mut Toolbox| {
                let shown = !*toolbox.inspector.classes;
                toolbox.inspector.classes.set(shown);
            })
            .tooltip(tr!("devtools.rules.classes")),
        glyph(MaterialSymbol::ADD)
            .on_press(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.add_rule(&live);
                }
            })
            .tooltip(tr!("devtools.rules.add-rule")),
    ]);
    let pseudo_panel = pseudo.then(|| pseudo_panel(panel));
    let class_panel = classes.then(|| class_panel(panel));
    column_of(
        [
            Some(bar),
            pseudo_panel.map(|panel| motion::unfold("pseudo", panel)),
            class_panel.map(|panel| motion::unfold("classes", panel)),
        ]
        .into_iter()
        .flatten(),
    )
    .fill_width()
    .any()
}

fn pseudo_panel(panel: &InspectorPanel) -> Element {
    let locks: Vec<String> = panel
        .selected_node()
        .map(|node| node.pseudo_class_locks.clone())
        .unwrap_or_default();
    container(
        grid_of(
            2,
            PSEUDO_CLASSES.iter().map(|pseudo| {
                let on = locks.iter().any(|lock| lock == pseudo);
                row_of([
                    checkbox(on)
                        .on_toggle(move |toolbox: &mut Toolbox, _: bool| {
                            if let Some(live) = toolbox.live().cloned() {
                                toolbox.inspector.toggle_pseudo_class(&live, pseudo);
                            }
                        })
                        .any(),
                    code(*pseudo).any(),
                ])
                .gap(Space::TIGHT)
                .align_items(Align::Center)
                .any()
            }),
        )
        .gap(Space::TIGHT),
    )
    .padding(Space::SNUG)
    .fill_width()
    .any()
}

fn class_panel(panel: &InspectorPanel) -> Element {
    let classes: Vec<String> = panel
        .selected_node()
        .and_then(|node| node.attribute("class"))
        .map(|classes| classes.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default();
    let field = match &*panel.edit {
        Some(Edit::Class { document }) => text_field(document)
            .placeholder(tr!("devtools.rules.add-class"))
            .control_size(ControlSize::Small)
            .autofocus(true)
            .on_submit(|toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.commit_style_edit(&live);
                }
            })
            .fill_width()
            .any(),
        _ => button(text(tr!("devtools.rules.add-class")))
            .ghost()
            .small()
            .on_press(|toolbox: &mut Toolbox| toolbox.inspector.begin_class())
            .any(),
    };
    let rows = classes.into_iter().map(|class| {
        let removed = class.clone();
        row_of([
            checkbox(true)
                .on_toggle(move |toolbox: &mut Toolbox, _: bool| {
                    let Some(live) = toolbox.live().cloned() else {
                        return;
                    };
                    let removed = removed.clone();
                    toolbox.inspector.change_classes(&live, move |classes| {
                        classes.retain(|class| *class != removed)
                    });
                })
                .any(),
            code(format!(".{class}")).any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .any()
    });
    container(column_of(std::iter::once(field).chain(rows)).gap(Space::TIGHT))
        .padding(Space::SNUG)
        .fill_width()
        .any()
}

fn rule_card(
    entry: &AppliedStyle,
    visible: &[(usize, &Declaration)],
    overridden: &HashSet<(ActorId, usize)>,
    sheets: &HashMap<String, StyleSheetForm>,
    edit: Option<&Edit>,
    system: bool,
) -> Element {
    let rule = &entry.rule;
    let syntax = theme().syntax();
    let actor = rule.actor.clone();
    let mut lines: Vec<Element> = rule
        .ancestor_data
        .iter()
        .filter_map(ancestor_line)
        .map(|line| code(line).color(syntax.color(Token::Keyword)).any())
        .collect();
    let selector_editing =
        matches!(edit, Some(Edit::Selector { rule: editing, .. }) if *editing == actor);
    let selector: Element = match (selector_editing, edit) {
        (true, Some(Edit::Selector { document, .. })) => inline_field(document),
        _ => {
            let shown = match (rule.is_element_style(), &entry.pseudo_element) {
                (true, _) => "element".to_owned(),
                (false, _) if rule.class_name == "CSSKeyframeRule" => {
                    rule.key_text.clone().unwrap_or_default()
                }
                _ => rule.selectors.join(", "),
            };
            let matched = entry.matched_selector_indexes.clone().unwrap_or_default();
            let mut spans = Vec::new();
            let mut offset = 0;
            for (index, part) in rule.selectors.iter().enumerate() {
                let end = offset + part.len();
                let color = match matched.is_empty() || matched.contains(&index) {
                    true => syntax.color(Token::Tag),
                    false => palette().text_muted,
                };
                if end <= shown.len() {
                    spans.push(TextSpan::new(offset..end).color(color));
                }
                offset = end + 2;
            }
            let selectable =
                !rule.is_element_style() && !system && rule.class_name == "CSSStyleRule";
            let label = rich_text(format!("{shown} {{"))
                .spans(spans)
                .family(Family::Monospace)
                .text_size(CODE_SIZE);
            match selectable {
                true => container(label)
                    .on_press(move |toolbox: &mut Toolbox| toolbox.inspector.begin_selector(&actor))
                    .any(),
                false => label.any(),
            }
        }
    };
    let source = source_label(rule, sheets).map(|label| {
        let sheet = rule.parent_style_sheet.clone();
        let line = rule.line.unwrap_or(1);
        button(text(label).caption().muted().no_wrap())
            .ghost()
            .small()
            .focusless()
            .on_press(move |toolbox: &mut Toolbox| {
                if let Some(sheet) = &sheet {
                    toolbox.reveal_style_sheet(sheet, line);
                }
            })
            .any()
    });
    lines.push(
        row_of([
            selector.grow(1.0).min_width(0.0),
            source.unwrap_or_else(|| spacer().any()),
        ])
        .align_items(Align::Center)
        .fill_width()
        .any(),
    );
    for (index, declaration) in visible {
        lines.push(declaration_row(
            rule,
            *index,
            declaration,
            overridden.contains(&(rule.actor.clone(), *index)),
            edit,
            system,
        ));
    }
    if !system {
        let adding = matches!(edit, Some(Edit::Declaration { rule: editing, index: None, .. }) if *editing == rule.actor);
        if adding
            && let Some(Edit::Declaration {
                document,
                field,
                name,
                ..
            }) = edit
        {
            let shown_name = match field {
                DeclarationField::Name => inline_field(document),
                DeclarationField::Value => code(format!("{name}: "))
                    .color(syntax.color(Token::Property))
                    .any(),
            };
            let value = match field {
                DeclarationField::Value => inline_field(document),
                DeclarationField::Name => spacer().any(),
            };
            lines.push(
                row_of([spacer().width(GLYPH + 4.0).any(), shown_name, value])
                    .align_items(Align::Center)
                    .any(),
            );
        }
    }
    let closing = rule.actor.clone();
    lines.push(
        container(code("}"))
            .on_press(move |toolbox: &mut Toolbox| {
                toolbox
                    .inspector
                    .begin_declaration(&closing, None, DeclarationField::Name);
            })
            .fill_width()
            .any(),
    );
    container(column_of(lines).gap(1.0).fill_width())
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .fill_width()
        .any()
}

fn inline_field(document: &TextDocument) -> Element {
    text_field(document)
        .control_size(ControlSize::Small)
        .plain(true)
        .font_size(CODE_SIZE)
        .autofocus(true)
        .on_submit(|toolbox: &mut Toolbox| {
            if let Some(live) = toolbox.live().cloned() {
                toolbox.inspector.commit_style_edit(&live);
            }
        })
        .on_key(|toolbox: &mut Toolbox, key: Key, _: Modifiers| match key {
            Key::Escape => {
                toolbox.inspector.cancel_edit();
                true
            }
            Key::Tab => {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.commit_style_edit(&live);
                }
                true
            }
            _ => false,
        })
        .min_width(80.0)
        .grow(1.0)
        .any()
}

fn declaration_row(
    rule: &RuleForm,
    index: usize,
    declaration: &Declaration,
    overridden: bool,
    edit: Option<&Edit>,
    system: bool,
) -> Element {
    let syntax = theme().syntax();
    let editing = match edit {
        Some(Edit::Declaration {
            rule: editing,
            index: Some(at),
            field,
            document,
            ..
        }) if *editing == rule.actor && *at == index => Some((*field, document)),
        _ => None,
    };
    let struck = overridden || !declaration.is_enabled() || !declaration.is_valid;
    let dim = |color: Color| match struck {
        true => color.with_alpha(0.55),
        false => color,
    };
    let actor = rule.actor.clone();
    let enabled = declaration.is_enabled();
    let enable: Element = match system {
        true => spacer().width(GLYPH + 4.0).any(),
        false => checkbox(enabled)
            .on_toggle(move |toolbox: &mut Toolbox, _: bool| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.toggle_declaration(&live, &actor, index);
                }
            })
            .any(),
    };
    let name: Element = match editing {
        Some((DeclarationField::Name, document)) => inline_field(document),
        _ => {
            let actor = rule.actor.clone();
            let mut label = rich_text(declaration.name.clone())
                .spans(vec![
                    TextSpan::new(0..declaration.name.len())
                        .color(dim(syntax.color(Token::Property))),
                ])
                .family(Family::Monospace)
                .text_size(CODE_SIZE);
            if struck {
                label = label.spans(vec![{
                    let mut span = TextSpan::new(0..declaration.name.len())
                        .color(dim(syntax.color(Token::Property)));
                    span.strikethrough = overridden;
                    span
                }]);
            }
            match system {
                true => label.any(),
                false => container(label)
                    .on_press(move |toolbox: &mut Toolbox| {
                        toolbox.inspector.begin_declaration(
                            &actor,
                            Some(index),
                            DeclarationField::Name,
                        )
                    })
                    .any(),
            }
        }
    };
    let value: Element = match editing {
        Some((DeclarationField::Value, document)) => inline_field(document),
        _ => {
            let shown = match declaration.is_important() {
                true => format!("{} !important;", declaration.value),
                false => format!("{};", declaration.value),
            };
            let mut span = TextSpan::new(0..shown.len()).color(dim(palette().text));
            span.strikethrough = overridden;
            let label = rich_text(shown)
                .spans(vec![span])
                .family(Family::Monospace)
                .text_size(CODE_SIZE);
            let actor = rule.actor.clone();
            let swatch = Color::parse_hex(declaration.value.trim()).map(|color| {
                container(spacer())
                    .size(10.0, 10.0)
                    .background(color)
                    .radius(Corner::Item)
                    .border(1.0, palette().outline)
                    .any()
            });
            let label = row_of(
                [swatch, Some(label.min_width(0.0).any())]
                    .into_iter()
                    .flatten(),
            )
            .gap(Space::TIGHT)
            .align_items(Align::Center);
            match system {
                true => label.any(),
                false => container(label)
                    .on_press(move |toolbox: &mut Toolbox| {
                        toolbox.inspector.begin_declaration(
                            &actor,
                            Some(index),
                            DeclarationField::Value,
                        )
                    })
                    .min_width(0.0)
                    .any(),
            }
        }
    };
    let warning = (!declaration.is_valid
        || !declaration.is_name_valid
        || declaration.inactive_css_data.is_some())
    .then(|| {
        let tip = match declaration.inactive_css_data.as_ref() {
            Some(data) => data
                .get("reason")
                .or_else(|| data.get("display"))
                .and_then(Value::as_str)
                .map_or_else(|| tr!("devtools.rules.inactive").to_string(), str::to_owned),
            None => tr!("devtools.rules.invalid").to_string(),
        };
        icon(MaterialSymbol::WARNING)
            .extent(Length::px(12.0))
            .color(palette().warning)
            .tooltip(tip)
    });
    row_of(
        [
            Some(enable),
            Some(name),
            Some(code(": ").muted().any()),
            Some(value.grow(1.0).min_width(0.0)),
            warning,
        ]
        .into_iter()
        .flatten(),
    )
    .align_items(Align::Center)
    .padding(Inset::edges(0.0, 0.0, 0.0, Space::SNUG.px()))
    .min_width(0.0)
    .fill_width()
    .any()
}
