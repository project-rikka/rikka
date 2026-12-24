use std::rc::Rc;

use glam::Vec3;
use modeler_edit::Layer;
use modeler_paint::Brush;
use rikka_app::prelude::*;
use rikka_rk3d::{ElementRef, Key as Name, PaintBlend, PaintNode};
use rikka_ui::hash_of;
use rikka_widgets::{color_well, column, row};
use serde_json::json;

use crate::command::Command;
use crate::modeler::Modeler;
use crate::painting::{Painting, materials, stack};

const ROW: f32 = 44.0;
const GLYPH: f32 = 18.0;
const NAME: f32 = 72.0;
const FIELD: f32 = 84.0;
const CHOICE: f32 = 150.0;
const CENTIMETRE: f32 = 0.01;
const SMALLEST: f32 = 0.05;
const LARGEST: f32 = 50.0;
/// Every blend with its key among the translations.
const BLENDS: [(PaintBlend, &str); 9] = [
    (PaintBlend::Normal, "normal"),
    (PaintBlend::Multiply, "multiply"),
    (PaintBlend::Screen, "screen"),
    (PaintBlend::Overlay, "overlay"),
    (PaintBlend::Add, "add"),
    (PaintBlend::Subtract, "subtract"),
    (PaintBlend::Darken, "darken"),
    (PaintBlend::Lighten, "lighten"),
    (PaintBlend::SoftLight, "soft-light"),
];

fn line(label: Label, control: impl View) -> Element {
    row! {
        text(label).caption().muted().no_wrap().width(NAME);
        container(control).grow(1.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

/// A share of the brush, from nothing to all.
fn share(label: Label, value: f32, set: fn(&mut Brush, f32)) -> Element {
    let change = move |modeler: &mut Modeler, value: f32| set(&mut modeler.paint.brush, value);
    line(
        label,
        row! {
            slider(value)
                .range(0.0..=1.0)
                .control_size(ControlSize::Small)
                .on_change(change)
                .grow(1.0);
            text(format!("{:.0} %", value * 100.0)).caption().tabular().no_wrap();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
}

fn by_pressure(label: Label, is_on: bool, set: fn(&mut Brush, bool)) -> Element {
    checkbox(is_on)
        .label(label)
        .control_size(ControlSize::Small)
        .on_toggle(move |modeler: &mut Modeler, is_on: bool| set(&mut modeler.paint.brush, is_on))
        .any()
}

fn shown(color: Vec3) -> Color {
    Color::rgb(color.x, color.y, color.z)
}

fn brush(modeler: &Modeler) -> Element {
    let brush = modeler.paint.brush;
    let size = number_field(brush.radius * 2.0 / CENTIMETRE)
        .range(SMALLEST..=LARGEST)
        .decimals(2)
        .step(0.1)
        .unit("cm")
        .control_size(ControlSize::Small)
        .on_commit(|modeler: &mut Modeler, size: f32| {
            modeler.paint.brush.radius = size * CENTIMETRE * 0.5;
        })
        .width(FIELD);
    let colors = row! {
        color_well(shown(brush.color))
            .alpha(false)
            .on_change(|modeler: &mut Modeler, color: Color| {
                modeler.take_color(Vec3::new(color.r, color.g, color.b));
            });
        Command::SwapColors.button(
            MaterialSymbol::SWAP_HORIZ,
            tr!("modeler.paint.swap"),
            modeler,
        );
        color_well(shown(modeler.paint.other_color))
            .alpha(false)
            .on_change(|modeler: &mut Modeler, color: Color| {
                modeler.paint.other_color = Vec3::new(color.r, color.g, color.b);
            });
    }
    .gap(Space::SNUG)
    .align_items(Align::Center);
    column! {
        line(tr!("modeler.paint.color"), colors);
        line(tr!("modeler.paint.size"), size);
        share(tr!("modeler.paint.hardness"), brush.hardness, |brush, value| {
            brush.hardness = value;
        });
        share(tr!("modeler.paint.opacity"), brush.opacity, |brush, value| {
            brush.opacity = value;
        });
        share(tr!("modeler.paint.flow"), brush.flow, |brush, value| {
            brush.flow = value;
        });
        line(
            tr!("modeler.paint.pressure"),
            row! {
                by_pressure(
                    tr!("modeler.paint.size"),
                    brush.pressure.size,
                    |brush, is_on| brush.pressure.size = is_on,
                );
                by_pressure(
                    tr!("modeler.paint.flow"),
                    brush.pressure.flow,
                    |brush, is_on| brush.pressure.flow = is_on,
                );
            }
            .gap(Space::SNUG),
        );
    }
    .gap(Space::TIGHT)
    .padding(Space::SNUG)
    .fill_width()
    .any()
}

fn material_picker(modeler: &Modeler, painting: &Painting) -> Option<Element> {
    let document = modeler.document()?;
    let known = materials(document, &modeler.painted_part()?);
    let chosen = known.iter().position(|one| *one == painting.material);
    let names: Vec<Label> = known
        .iter()
        .map(|one: &ElementRef| Label::from(one.key.as_str()))
        .collect();
    (known.len() > 1).then(|| {
        line(
            tr!("modeler.operation.material"),
            combo(chosen)
                .options(names)
                .control_size(ControlSize::Small)
                .on_select(move |modeler: &mut Modeler, chosen: usize| {
                    if let Some(material) = known.get(chosen) {
                        modeler.choose_material(material.clone());
                    }
                })
                .width(CHOICE),
        )
    })
}

fn kind(node: &PaintNode) -> MaterialSymbol {
    match node {
        PaintNode::Image { follows: true, .. } => MaterialSymbol::DRAW,
        PaintNode::Image { .. } | PaintNode::Projection { .. } => MaterialSymbol::IMAGE,
        PaintNode::Color { .. } => MaterialSymbol::FORMAT_COLOR_FILL,
        PaintNode::Shape { .. } => MaterialSymbol::INTERESTS,
        PaintNode::Stroke { .. } => MaterialSymbol::GESTURE,
        PaintNode::Gradient { .. } => MaterialSymbol::GRADIENT,
        PaintNode::Noise { .. } => MaterialSymbol::GRAIN,
        PaintNode::Pattern { .. } => MaterialSymbol::TEXTURE,
        PaintNode::Region { .. } => MaterialSymbol::CATEGORY,
        PaintNode::Surface { .. } => MaterialSymbol::DEPLOYED_CODE,
        PaintNode::Ramp { .. } | PaintNode::Adjust { .. } => MaterialSymbol::TUNE,
        PaintNode::Blend { .. } => MaterialSymbol::LAYERS,
    }
}

fn chosen_layer(layer: &Layer) -> Element {
    let options = BLENDS.map(|(_, key)| {
        let label = rikka_i18n::translate(&format!("modeler.blend.{key}"));
        Label::from(label.unwrap_or_default())
    });
    let at = BLENDS.iter().position(|(mode, _)| *mode == layer.mode);
    let key = layer.key.clone();
    let faded = layer.key.clone();
    column! {
        line(
            tr!("modeler.paint.blend"),
            combo(at)
                .options(options)
                .control_size(ControlSize::Small)
                .on_select(move |modeler: &mut Modeler, chosen: usize| {
                    modeler.set_layer(&key, "blend", json!(BLENDS[chosen].0));
                })
                .width(CHOICE),
        );
        line(
            tr!("modeler.paint.opacity"),
            number_field(layer.opacity * 100.0)
                .range(0.0..=100.0)
                .decimals(0)
                .unit("%")
                .control_size(ControlSize::Small)
                .on_commit(move |modeler: &mut Modeler, value: f32| {
                    modeler.set_layer(&faded, "opacity", json!(value / 100.0));
                })
                .width(FIELD),
        );
    }
    .gap(Space::TIGHT)
    .padding(Space::SNUG)
    .fill_width()
    .any()
}

struct Row {
    key: Name,
    name: Label,
    symbol: MaterialSymbol,
    hidden: bool,
    has_mask: bool,
}

fn layer_row(layer: &Row) -> Element {
    let (key, hidden) = (layer.key.clone(), layer.hidden);
    let chosen = layer.key.clone();
    let eye = match hidden {
        true => MaterialSymbol::VISIBILITY_OFF,
        false => MaterialSymbol::VISIBILITY,
    };
    let name = text(layer.name.clone()).no_wrap().shrink(1.0);
    let face = row! {
        button(icon(eye))
            .ghost()
            .small()
            .icon_only()
            .focusless()
            .on_press(move |modeler: &mut Modeler| {
                modeler.set_layer(&key, "hidden", json!(!hidden));
            })
            .tooltip(match hidden {
                true => tr!("modeler.paint.show"),
                false => tr!("modeler.paint.hide"),
            });
        icon(layer.symbol)
            .extent(Length::px(GLYPH))
            .color(palette().text_muted);
        if hidden { name.muted() } else { name };
        spacer().grow(1.0);
        if layer.has_mask {
            icon(MaterialSymbol::VIGNETTE)
                .extent(Length::px(GLYPH))
                .color(palette().text_muted);
        }
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width();
    container(face)
        .padding(Inset::xy(Space::SNUG, Space::TIGHT))
        .radius(Corner::Item)
        .on_press(move |modeler: &mut Modeler| modeler.choose_layer(chosen.clone()))
        .focusless()
        .height(ROW)
        .fill_width()
        .any()
}

fn footer(modeler: &Modeler, stack: &[Layer]) -> Element {
    let chosen = modeler.paint.layer.as_ref();
    let at = chosen.and_then(|key| stack.iter().position(|layer| layer.key == *key));
    let beside = |next: Option<usize>| next.and_then(|next| Some(stack.get(next)?.key.clone()));
    let (above, below) = (
        beside(at.map(|at| at + 1)),
        beside(at.and_then(|at| at.checked_sub(1))),
    );
    let mover = |symbol: MaterialSymbol, label: Label, field: &'static str, to: Option<Name>| {
        let moved = chosen.cloned();
        button(icon(symbol))
            .ghost()
            .small()
            .icon_only()
            .focusless()
            .enabled(to.is_some())
            .on_press(move |modeler: &mut Modeler| {
                if let (Some(layer), Some(to)) = (&moved, &to) {
                    modeler.set_layer(layer, field, json!(to));
                }
            })
            .tooltip(label)
    };
    row! {
        button(icon(MaterialSymbol::ADD))
            .ghost()
            .small()
            .icon_only()
            .focusless()
            .enabled(Command::AddDrawing.enabled(modeler))
            .on_press(Modeler::add_drawing)
            .tooltip(Command::AddDrawing.tooltip(tr!("modeler.paint.add")));
        mover(
            MaterialSymbol::ARROW_UPWARD,
            tr!("modeler.paint.raise"),
            "above",
            above,
        );
        mover(
            MaterialSymbol::ARROW_DOWNWARD,
            tr!("modeler.paint.lower"),
            "below",
            below,
        );
        spacer().grow(1.0);
        button(icon(MaterialSymbol::DELETE))
            .ghost()
            .small()
            .icon_only()
            .focusless()
            .enabled(at.is_some())
            .on_press(Modeler::remove_layer)
            .tooltip(tr!("modeler.paint.remove"));
    }
    .gap(Space::TIGHT)
    .padding(Space::TIGHT)
    .fill_width()
    .any()
}

/// The brush, and the layers of the painting with the topmost first.
pub(crate) fn panel(modeler: &Modeler) -> impl View {
    let (Some(document), Some(painting)) = (modeler.document(), &modeler.paint.painting) else {
        return status_page(MaterialSymbol::LAYERS, tr!("modeler.choose_part")).any();
    };
    let stack = stack(document, &painting.material, painting.slot);
    let chosen = modeler.paint.layer.as_ref();
    let rows: Rc<[Row]> = stack
        .iter()
        .rev()
        .map(|layer| Row {
            name: match layer.name.is_empty() {
                true => Label::from(layer.key.as_str()),
                false => Label::from(layer.name.as_str()),
            },
            symbol: kind(&layer.node),
            hidden: layer.hidden,
            has_mask: layer.has_mask,
            key: layer.key.clone(),
        })
        .collect();
    let at = rows.iter().position(|row| Some(&row.key) == chosen);
    let named = Rc::clone(&rows);
    let list = match rows.is_empty() {
        true => status_page(MaterialSymbol::LAYERS, tr!("modeler.paint.no_layers"))
            .fill()
            .any(),
        false => lazy_column(rows.len(), move |slot| layer_row(&rows[slot.index]))
            .uniform(ROW)
            .selected(at)
            .lit(true)
            .focusable(false)
            .named(move |at| hash_of(&named[at].key))
            .padding(Space::TIGHT)
            .fill()
            .any(),
    };
    let held = chosen.and_then(|key| stack.iter().find(|layer| layer.key == *key));
    let settings = held.map(|layer| chosen_layer(layer).keyed(&layer.key));
    column! {
        brush(modeler);
        rule();
        material_picker(modeler, painting).map(|one| container(one).padding(Space::SNUG));
        collapsible(settings).fill_width();
        container(list).grow(1.0).fill_width();
        rule();
        footer(modeler, &stack);
    }
    .fill()
    .any()
}
