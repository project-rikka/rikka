use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_theme::Token;

use crate::toolbox::Toolbox;
use crate::widgets::{ROW, code, empty, tree};

pub(crate) fn view(toolbox: &Toolbox) -> Element {
    let panel = &toolbox.inspector;
    let filter = panel.computed_filter.text().to_lowercase();
    let browser = *panel.browser_styles;
    let values = Arc::clone(&panel.computed);
    let matched = Arc::clone(&panel.matched);
    let shown: Vec<(String, browser_devtools::ComputedValue)> = values
        .iter()
        .filter(|(_, value)| browser || value.matched)
        .filter(|(name, value)| {
            filter.is_empty()
                || name.to_lowercase().contains(&filter)
                || value.value.to_lowercase().contains(&filter)
        })
        .cloned()
        .collect();
    let bar = crate::widgets::bar([
        search_field(&panel.computed_filter)
            .placeholder(tr!("devtools.computed.filter"))
            .control_size(ControlSize::Small)
            .grow(1.0)
            .min_width(0.0)
            .any(),
        row_of([
            checkbox(browser)
                .on_toggle(|toolbox: &mut Toolbox, on: bool| {
                    if let Some(live) = toolbox.live().cloned() {
                        toolbox.inspector.set_browser_styles(&live, on);
                    }
                })
                .any(),
            text(tr!("devtools.computed.browser-styles"))
                .caption()
                .no_wrap()
                .any(),
        ])
        .gap(Space::TIGHT)
        .align_items(Align::Center)
        .any(),
    ]);
    if shown.is_empty() {
        return column_of([
            bar,
            empty(MaterialSymbol::STYLE, tr!("devtools.computed.empty")),
        ])
        .fill()
        .any();
    }
    let syntax = theme().syntax();
    let mut rows: Vec<Element> = Vec::new();
    for (name, value) in shown {
        let expanded = matched.get(&name);
        let toggled = name.clone();
        rows.push(
            container(tree::row(
                0,
                Some(tree::twisty(expanded.is_some()).any()),
                row_of([
                    code(format!("{name}: "))
                        .color(syntax.color(Token::Property))
                        .any(),
                    code(value.value.clone()).min_width(0.0).any(),
                ])
                .min_width(0.0)
                .any(),
            ))
            .on_press(move |toolbox: &mut Toolbox| {
                if let Some(live) = toolbox.live().cloned() {
                    toolbox.inspector.toggle_matched(&live, &toggled);
                }
            })
            .height(ROW)
            .fill_width()
            .any(),
        );
        if let Some(found) = expanded {
            for selector in &found.matched {
                let rule = found.rules.iter().find(|rule| rule.actor == selector.rule);
                let source = rule
                    .and_then(|rule| {
                        rule.href
                            .as_deref()
                            .map(crate::widgets::short_url)
                            .map(|href| match rule.line {
                                Some(line) => format!("{href}:{line}"),
                                None => href,
                            })
                    })
                    .unwrap_or_default();
                let best = selector.status >= 2;
                rows.push(tree::row(
                    2,
                    None,
                    row_of([
                        code(selector.selector.clone())
                            .color(match best {
                                true => syntax.color(Token::Tag),
                                false => palette().text_muted,
                            })
                            .min_width(0.0)
                            .grow(1.0)
                            .any(),
                        code(selector.value.clone()).muted().any(),
                        text(source).caption().muted().no_wrap().any(),
                    ])
                    .gap(Space::SNUG)
                    .fill_width()
                    .any(),
                ));
            }
        }
    }
    column_of([
        bar,
        scrollable(
            column_of(rows)
                .padding(Inset::xy(Space::SNUG, Space::TIGHT))
                .fill_width(),
        )
        .fill()
        .any(),
    ])
    .fill()
    .any()
}
