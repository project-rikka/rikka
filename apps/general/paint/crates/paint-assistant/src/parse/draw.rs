use rikka_assist_steps::{Fields, Parsed, color, point};
use rikka_figure::{Form, Look, Pen, Shape};
use rikka_image_edit::{
    Anchor, Brush, BrushStroke, Gradient, GradientInk, Ink, Mark, PathMark, StrokeStyle,
    Tool as MarkTool,
};
use rikka_types::{Color, Point};
use serde_json::Value as Json;

use super::common::{flood, layer, path, sized, trail};
use crate::object_change::{LINE_WIDTH, framed};
use crate::order::{DrawStep, Drawing, Letters, Placing, TextOrder};
use crate::svg::outlines;
use crate::vocabulary::{ALIGNS, ANCHORS, CAPS, FILL_RULES, GRADIENTS, JOINS};

const BRUSH_SIZE: f32 = 20.0;

pub(super) fn step(kind: &str, fields: &mut Fields) -> Parsed<DrawStep> {
    Ok(DrawStep {
        layer: layer(fields, "layer")?,
        label: fields.name("as")?,
        drawing: match kind {
            "text" => Drawing::Text(text(fields)?),
            "rectangle" | "ellipse" => Drawing::Object(shape(kind, fields)?),
            "path" => Drawing::Object(Form::Path(path_mark(fields)?)),
            "line" | "arrow" => Drawing::Object(line(kind, fields)?),
            "brush" | "eraser" => Drawing::Strokes(strokes(kind, fields)?),
            "pen" | "highlighter" => Drawing::Marks(vec![mark(kind, fields)?]),
            "gradient" => Drawing::Gradient(gradient(fields)?),
            "bucket" => Drawing::Bucket {
                flood: flood(fields)?,
                color: ink(fields)?,
            },
            "erase" => Drawing::Erase(fields.color("color")?.unwrap_or(Color::WHITE)),
            _ => Drawing::Fill(ink(fields)?),
        },
    })
}

fn ink(fields: &mut Fields) -> Parsed<Color> {
    fields.needed_read("color", color)
}

pub(super) fn width(fields: &mut Fields) -> Parsed<Option<f32>> {
    fields.number_in("width", 0.5..=500.0, " px")
}

fn line(kind: &str, fields: &mut Fields) -> Parsed<Form> {
    let (from, to) = (fields.needed_point("from")?, fields.needed_point("to")?);
    let pen = Pen::new(ink(fields)?, width(fields)?.unwrap_or(LINE_WIDTH));
    Ok(match kind {
        "arrow" => Form::Arrow { from, to, pen },
        _ => Form::Line { from, to, pen },
    })
}

fn outline(fields: &mut Fields) -> Parsed<Option<Pen>> {
    let stroke = fields.optional_color("stroke")?.flatten();
    match (stroke, width(fields)?) {
        (Some(color), width) => Ok(Some(Pen::new(color, width.unwrap_or(LINE_WIDTH)))),
        (None, None) => Ok(None),
        (None, Some(_)) => Err("`width` is the outline's; give `stroke` its color".to_owned()),
    }
}

fn shape(kind: &str, fields: &mut Fields) -> Parsed<Form> {
    let frame = framed(fields.needed_read("rect", sized)?)
        .rotated(fields.number("angle")?.unwrap_or_default());
    let look = Look {
        fill: fields.optional_color("fill")?.flatten(),
        outline: outline(fields)?,
    };
    if look.fill.is_none() && look.outline.is_none() {
        return Err("give `fill`, `stroke` or both, as colors".to_owned());
    }
    let shape = match kind {
        "ellipse" => Shape::Ellipse,
        _ => Shape::Rectangle {
            radius: fields
                .number_in("radius", 0.0..=100_000.0, " px")?
                .unwrap_or_default(),
        },
    };
    Ok(Form::Shape { shape, frame, look })
}

fn path_mark(fields: &mut Fields) -> Parsed<PathMark> {
    let mut figure = PathMark::new(fields.needed_read("d", path)?);
    let rule = fields.choice("fill_rule", &FILL_RULES)?.unwrap_or_default();
    let join = fields.choice("join", &JOINS)?.unwrap_or_default();
    let cap = fields.choice("cap", &CAPS)?.unwrap_or_default();
    let fill = fields.optional_color("fill")?.flatten();
    let outline = outline(fields)?;
    if fill.is_none() && outline.is_none() {
        return Err("give `fill`, `stroke` or both, as colors".to_owned());
    }
    if let Some(fill) = fill {
        figure = figure.filled(fill, rule);
    }
    if let Some(pen) = outline {
        figure = figure.stroked(pen.color, StrokeStyle::new(pen.width).join(join).cap(cap));
    }
    Ok(figure.antialiased(fields.flag("antialias")?.unwrap_or(true)))
}

fn strokes(kind: &str, fields: &mut Fields) -> Parsed<Vec<BrushStroke>> {
    let trails = match (fields.read("points", trail)?, fields.read("d", path)?) {
        (Some(points), None) => vec![points],
        (None, Some(path)) => outlines(&path)
            .into_iter()
            .map(|outline| outline.into_iter().map(|(x, y)| Point::new(x, y)).collect())
            .collect(),
        _ => return Err("give one of `points` or `d`".to_owned()),
    };
    let mut brush = Brush::new(
        fields
            .number_in("size", 1.0..=500.0, " px")?
            .unwrap_or(BRUSH_SIZE),
    );
    brush.hardness = fields.percent("hardness")?.unwrap_or(1.0);
    brush.opacity = fields.percent("opacity")?.unwrap_or(1.0);
    brush.flow = fields.percent("flow")?.unwrap_or(1.0);
    brush.antialiased = fields.flag("antialias")?.unwrap_or(true);
    let ink = match (kind, fields.color("color")?) {
        ("eraser", color) => Ink::Erase {
            background: color.unwrap_or(Color::WHITE),
        },
        (_, Some(color)) => Ink::Paint(color),
        (_, None) => return Err("draw.brush needs `color`".to_owned()),
    };
    Ok(trails
        .into_iter()
        .filter_map(|trail| BrushStroke::from_points(brush, ink, trail))
        .collect())
}

fn mark(kind: &str, fields: &mut Fields) -> Parsed<Mark> {
    let tool = match kind {
        "highlighter" => MarkTool::Highlighter,
        _ => MarkTool::Pen,
    };
    let points = fields.needed_read("points", trail)?;
    let width = width(fields)?.unwrap_or(LINE_WIDTH) / tool.thickness(1.0);
    let mut points = points.into_iter();
    let first = points.next().ok_or("`points` is empty")?;
    let mut mark = Mark::new(tool, ink(fields)?, width, first);
    points.for_each(|point| {
        mark.extend_to(point);
    });
    Ok(mark)
}

fn gradient(fields: &mut Fields) -> Parsed<Gradient> {
    let shape = fields.choice("shape", &GRADIENTS)?.unwrap_or_default();
    let (from, to) = (fields.needed_point("from")?, fields.needed_point("to")?);
    if from == to {
        return Err("`from` and `to` are the same point; a gradient needs a length".to_owned());
    }
    let ink = match (fields.read("colors", colors)?, fields.read("fade", fade)?) {
        (Some(colors), None) => colors,
        (None, Some(fade)) => fade,
        _ => return Err("give one of `colors` or `fade`".to_owned()),
    };
    Ok(Gradient::new(shape, from, to, ink))
}

fn colors(value: &Json) -> Parsed<GradientInk> {
    match value.as_array().map(Vec::as_slice) {
        Some([from, to]) => Ok(GradientInk::Colors {
            from: color(from)?,
            to: color(to)?,
        }),
        _ => Err(format!("{value} is no [start, end] of colors")),
    }
}

fn fade(value: &Json) -> Parsed<GradientInk> {
    let shares = point(value)?;
    let fits = |percent: f32| (0.0..=100.0).contains(&percent);
    match fits(shares.x) && fits(shares.y) {
        true => Ok(GradientInk::Fade {
            from: shares.x / 100.0,
            to: shares.y / 100.0,
        }),
        false => Err(format!("{value} is no [start, end] of percentages")),
    }
}

fn text(fields: &mut Fields) -> Parsed<TextOrder> {
    let letters = letters(fields)?;
    let place =
        placing(fields)?.ok_or("place the text `at` a point or `inside` [x, y, width, height]")?;
    Ok(TextOrder { letters, place })
}

pub(super) fn letters(fields: &mut Fields) -> Parsed<Letters> {
    Ok(Letters {
        text: fields.read("text", |value| match value.as_str() {
            Some(text) if !text.trim().is_empty() => Ok(text.to_owned()),
            _ => Err("it is empty".to_owned()),
        })?,
        font: fields.name("font")?,
        size: fields.number_in("size", 1.0..=2000.0, " px")?,
        weight: fields
            .number_in("weight", 1.0..=1000.0, "")?
            .map(|weight| weight.round() as u16),
        italic: fields.flag("italic")?,
        align: fields.choice("align", &ALIGNS)?,
        wrap: fields.read("wrap", |value| {
            value
                .as_u64()
                .and_then(|width| u32::try_from(width).ok())
                .map(|width| (width > 0).then_some(width))
                .ok_or_else(|| format!("{value} is no box width in px, or 0 for none"))
        })?,
        antialias: fields.flag("antialias")?,
        color: fields.color("color")?,
    })
}

pub(super) fn placing(fields: &mut Fields) -> Parsed<Option<Placing>> {
    let anchor: Option<Anchor> = fields.choice("anchor", &ANCHORS)?;
    match (fields.point("at")?, fields.read("inside", sized)?) {
        (Some(at), None) => Ok(Some(Placing::At {
            point: (at.x, at.y),
            anchor: anchor.unwrap_or(Anchor::TopLeft),
        })),
        (None, Some(rect)) => Ok(Some(Placing::Inside {
            rect,
            anchor: anchor.unwrap_or(Anchor::Center),
        })),
        (None, None) if anchor.is_none() => Ok(None),
        (None, None) => Err("`anchor` goes with `at` or `inside`".to_owned()),
        (Some(_), Some(_)) => Err("give `at` or `inside`, not both".to_owned()),
    }
}
