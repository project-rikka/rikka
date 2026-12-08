use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Arc;

use rikka_app::prelude::*;
use serde_json::Value;

use crate::toolbox::Toolbox;
use crate::widgets::{code, empty, glyph, heading};

#[derive(Clone, Debug, Default)]
struct RuleChanges {
    ancestors: Vec<String>,
    removed: Vec<String>,
    added: Vec<String>,
}

fn text(value: &Value, name: &str) -> String {
    value
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn declarations(change: &Value, field: &str) -> Vec<String> {
    change
        .get(field)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|declaration| {
            format!(
                "{}: {};",
                text(declaration, "property"),
                text(declaration, "value")
            )
        })
        .collect()
}

fn grouped(changes: &[Value]) -> BTreeMap<String, BTreeMap<String, RuleChanges>> {
    let mut sources: BTreeMap<String, BTreeMap<String, RuleChanges>> = BTreeMap::new();
    for change in changes {
        let source = change.get("source");
        let href = source
            .map(|source| text(source, "href"))
            .filter(|href| !href.is_empty());
        let label =
            href.unwrap_or_else(
                || match source.map(|source| text(source, "type")).as_deref() {
                    Some("element") => tr!("devtools.rules.inline").to_string(),
                    _ => tr!("devtools.rules.inline-sheet").to_string(),
                },
            );
        let selector = match text(change, "selector") {
            selector if selector.is_empty() => "element".to_owned(),
            selector => selector,
        };
        let rule = sources
            .entry(label)
            .or_default()
            .entry(selector)
            .or_default();
        rule.ancestors = change
            .get("ancestors")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|ancestor| format!("@{} {}", text(ancestor, "type"), text(ancestor, "value")))
            .collect();
        for removed in declarations(change, "remove") {
            match rule.added.iter().position(|added| *added == removed) {
                Some(at) => {
                    rule.added.remove(at);
                }
                None => rule.removed.push(removed),
            }
        }
        for added in declarations(change, "add") {
            match rule.removed.iter().position(|removed| *removed == added) {
                Some(at) => {
                    rule.removed.remove(at);
                }
                None => rule.added.push(added),
            }
        }
    }
    sources
}

fn as_text(sources: &BTreeMap<String, BTreeMap<String, RuleChanges>>) -> String {
    let mut out = String::new();
    for (source, rules) in sources {
        let _ = writeln!(out, "/* {source} */");
        for (selector, rule) in rules {
            let _ = writeln!(out, "{selector} {{");
            for removed in &rule.removed {
                let _ = writeln!(out, "/* - {removed} */");
            }
            for added in &rule.added {
                let _ = writeln!(out, "  {added}");
            }
            let _ = writeln!(out, "}}\n");
        }
    }
    out
}

pub(crate) fn view(toolbox: &Toolbox) -> Element {
    let changes = Arc::clone(&toolbox.inspector.changes);
    let sources = grouped(&changes);
    let empty_changes = sources.values().all(|rules| {
        rules
            .values()
            .all(|rule| rule.added.is_empty() && rule.removed.is_empty())
    });
    if empty_changes {
        return empty(MaterialSymbol::DIFFERENCE, tr!("devtools.changes.empty"));
    }
    let all = as_text(&sources);
    let bar = crate::widgets::bar([
        spacer().grow(1.0).any(),
        copy_button(all).labeled().any(),
        glyph(MaterialSymbol::DELETE_SWEEP)
            .on_press(|toolbox: &mut Toolbox| toolbox.inspector.clear_changes())
            .tooltip(tr!("devtools.changes.clear")),
    ]);
    let mut lines: Vec<Element> = Vec::new();
    for (source, rules) in &sources {
        lines.push(heading(Label::from(source.clone())));
        for (selector, rule) in rules {
            if rule.added.is_empty() && rule.removed.is_empty() {
                continue;
            }
            for ancestor in &rule.ancestors {
                lines.push(code(ancestor.clone()).muted().any());
            }
            lines.push(code(format!("{selector} {{")).any());
            for removed in &rule.removed {
                lines.push(
                    container(code(format!("- {removed}")).color(palette().danger))
                        .background(palette().danger.with_alpha(0.08))
                        .fill_width()
                        .any(),
                );
            }
            for added in &rule.added {
                lines.push(
                    container(code(format!("+ {added}")).color(palette().success))
                        .background(palette().success.with_alpha(0.08))
                        .fill_width()
                        .any(),
                );
            }
            lines.push(code("}").any());
        }
    }
    column_of([
        bar,
        scrollable(column_of(lines).gap(1.0).padding(Space::SNUG).fill_width())
            .fill()
            .any(),
    ])
    .fill()
    .any()
}
