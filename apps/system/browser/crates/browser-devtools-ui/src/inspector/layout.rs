use std::sync::Arc;

use rikka_app::prelude::*;
use serde_json::{Map, Value};

use crate::toolbox::Toolbox;
use crate::widgets::{code, empty, heading};

const BOX_PROPERTIES: [&str; 6] = [
    "box-sizing",
    "display",
    "float",
    "line-height",
    "position",
    "z-index",
];

fn number(layout: &Map<String, Value>, name: &str) -> String {
    match layout.get(name) {
        Some(Value::Number(value)) => {
            let value = value.as_f64().unwrap_or_default();
            match value.fract() == 0.0 {
                true => format!("{}", value as i64),
                false => format!("{value:.2}"),
            }
        }
        Some(Value::String(value)) => value.trim_end_matches("px").to_owned(),
        _ => "-".to_owned(),
    }
}

fn layer(
    label: Label,
    color: Color,
    layout: &Map<String, Value>,
    prefix: &str,
    suffix: &str,
    inner: Element,
) -> Element {
    let side = |edge: &str| code(number(layout, &format!("{prefix}-{edge}{suffix}"))).any();
    container(
        column_of([
            row_of([
                text(label).caption().muted().no_wrap().any(),
                spacer().grow(1.0).any(),
            ])
            .fill_width()
            .any(),
            container(side("top"))
                .align_x(Align::Center)
                .fill_width()
                .any(),
            row_of([
                side("left"),
                container(inner).center().grow(1.0).any(),
                side("right"),
            ])
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width()
            .any(),
            container(side("bottom"))
                .align_x(Align::Center)
                .fill_width()
                .any(),
        ])
        .gap(Space::TIGHT),
    )
    .padding(Space::SNUG)
    .background(color)
    .border(1.0, palette().outline)
    .fill_width()
    .any()
}

pub(crate) fn view(toolbox: &Toolbox) -> Element {
    let panel = &toolbox.inspector;
    let model = Arc::clone(&panel.box_model);
    if model.layout.is_empty() {
        return empty(MaterialSymbol::GRID_VIEW, tr!("devtools.layout.empty"));
    }
    let layout = &model.layout;
    let content = code(format!(
        "{} × {}",
        number(layout, "width"),
        number(layout, "height")
    ))
    .any();
    let padding = layer(
        tr!("devtools.layout.padding"),
        Color::rgba(0.42, 0.33, 0.73, 0.18),
        layout,
        "padding",
        "",
        content,
    );
    let border = layer(
        tr!("devtools.layout.border"),
        Color::rgba(0.95, 0.75, 0.25, 0.18),
        layout,
        "border",
        "-width",
        padding,
    );
    let margin = layer(
        tr!("devtools.layout.margin"),
        Color::rgba(0.93, 0.55, 0.25, 0.18),
        layout,
        "margin",
        "",
        border,
    );
    let properties = BOX_PROPERTIES.iter().map(|name| {
        row_of([
            code(*name).muted().width(Length::portion(0.5)).any(),
            code(layout.get(*name).map(value_text).unwrap_or_default()).any(),
        ])
        .fill_width()
        .any()
    });
    let mut sections: Vec<Element> = vec![
        heading(tr!("devtools.layout.box-model")),
        container(margin).padding(Space::SNUG).fill_width().any(),
        column_of(properties)
            .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
            .fill_width()
            .any(),
    ];
    sections.push(heading(tr!("devtools.layout.flexbox")));
    match &model.flexbox {
        Some(flexbox) => {
            let shown = *panel.flexbox_shown;
            let direction = flexbox
                .get("properties")
                .and_then(|properties| properties.get("flex-direction"))
                .map(value_text)
                .unwrap_or_default();
            sections.push(
                row_of([
                    checkbox(shown)
                        .on_toggle(|toolbox: &mut Toolbox, _: bool| {
                            if let Some(live) = toolbox.live().cloned() {
                                toolbox.inspector.toggle_flexbox(&live);
                            }
                        })
                        .any(),
                    text(tr!("devtools.layout.flex-container")).caption().any(),
                    code(direction).muted().any(),
                ])
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
                .any(),
            );
        }
        None => sections.push(
            container(text(tr!("devtools.layout.no-flexbox")).caption().muted())
                .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
                .any(),
        ),
    }
    sections.push(heading(tr!("devtools.layout.grid")));
    if model.grids.is_empty() {
        sections.push(
            container(text(tr!("devtools.layout.no-grid")).caption().muted())
                .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
                .any(),
        );
    }
    for grid in &model.grids {
        let on = grid
            .container
            .as_ref()
            .is_some_and(|container| panel.grids_shown.contains(container));
        let label = grid
            .container
            .as_ref()
            .map(|container| panel.markup.search_label(container))
            .unwrap_or_else(|| "grid".to_owned());
        let toggled = grid.clone();
        sections.push(
            row_of([
                checkbox(on)
                    .on_toggle(move |toolbox: &mut Toolbox, _: bool| {
                        if let Some(live) = toolbox.live().cloned() {
                            toolbox.inspector.toggle_grid(&live, &toggled);
                        }
                    })
                    .any(),
                code(label).any(),
            ])
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .padding(Inset::xy(Space::NORMAL, Space::TIGHT))
            .any(),
        );
    }
    scrollable(column_of(sections).fill_width()).fill().any()
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}
