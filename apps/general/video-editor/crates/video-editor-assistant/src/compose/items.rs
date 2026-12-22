use rikka_figure::{Band, Lettering, Look, Pen, Shadow, Shape, ShapeKind};
use rikka_types::Point;
use video_editor_project::{
    Appearance, Area, Art, Camera, ClipId, Edit, EffectSlot, Format, Graphic, Item, Mirror,
    Placement, Redraw, Region, Source, lettering,
};

use super::Working;
use crate::order::{
    CameraLook, Caption, FootageLook, ItemStep, Place, RegionLook, ShapeLook, Stroke, TextLook,
    Timing,
};
use crate::time::Parsed;

const ITEM_SECONDS: f64 = 3.0;
const CAPTION_SHARE: f32 = 0.055;
const CAPTION_LINE: f32 = 0.86;
const CAPTION_WRAP: f32 = 0.8;
const STAR_DEPTH: f32 = 0.5;

pub(super) fn apply(working: &mut Working<'_>, step: &ItemStep) -> Parsed<()> {
    let format = working.project.format();
    match step {
        ItemStep::Text {
            timing,
            look,
            place,
        } => {
            let text = look.text.clone().unwrap_or_default();
            if text.trim().is_empty() {
                return Err("give `text`".to_owned());
            }
            let lettering = lettered(lettering(format, &text), look)?;
            let graphic = Graphic::new(Art::text(lettering)).with_placement(placed(
                format,
                Placement::default(),
                place,
            )?);
            insert(working, timing, Item::Graphic(graphic), "text").map(|_| ())
        }
        ItemStep::Shape {
            timing,
            look,
            place,
        } => {
            let kind = look.shape.unwrap_or(ShapeKind::Rectangle);
            let art = shaped(Art::starting_shape(kind, format), look)?;
            let graphic =
                Graphic::new(art).with_placement(placed(format, Placement::default(), place)?);
            insert(working, timing, Item::Graphic(graphic), "shape").map(|_| ())
        }
        ItemStep::Line {
            timing,
            from,
            to,
            stroke,
            arrow,
        } => {
            let (_, _, placement) = Placement::spanning(format, *from, *to);
            let art = Art::Line {
                reach: *to - *from,
                pen: Pen::new(stroke.color, stroke.width),
                arrow: *arrow,
            };
            let graphic = Graphic::new(art).with_placement(placement);
            insert(working, timing, Item::Graphic(graphic), "line").map(|_| ())
        }
        ItemStep::Range {
            timing,
            look,
            place,
            effect,
        } => {
            let region = regioned(
                Region::whole().with_placement(placed(format, Placement::default(), place)?),
                look,
                format,
            )?;
            let id = insert(working, timing, Item::Region(region), "effect range")?;
            let slot = effect
                .clone()
                .map_or_else(Region::starting_effect, EffectSlot::new);
            working.apply(&Edit::Effects {
                clip: id,
                effects: vec![slot],
            })?;
            Ok(())
        }
        ItemStep::Camera { timing, look } => {
            let camera = camera(Camera::default(), look, None, format);
            insert(working, timing, Item::Camera(camera), "camera").map(|_| ())
        }
        ItemStep::Set {
            clip,
            place,
            text,
            shape,
            footage,
            region,
            camera: camera_look,
        } => {
            let id = working.id(clip)?;
            let clip = working.clip(id);
            let at = match clip.covers(working.playhead) {
                true => working.playhead,
                false => clip.start(),
            };
            let kind = kind_of(clip.source());
            let refuse = |what: &str| {
                Err(format!(
                    "c{} is {kind}; {what} fields do not apply",
                    id.number()
                ))
            };
            let appearance = match clip.source() {
                Source::Graphic(_) => {
                    if !footage.is_empty() || !region.is_empty() || !camera_look.is_empty() {
                        return refuse("footage, range or camera");
                    }
                    let art = clip.art_at(at).ok_or("this graphic has no art")?;
                    let art = match art {
                        Art::Text { .. } if !shape.is_empty() => return refuse("shape"),
                        Art::Text { lettering, reveal } => Art::Text {
                            lettering: lettered(lettering, text)?,
                            reveal,
                        },
                        _ if !text.is_empty() => return refuse("text"),
                        Art::Shape { .. } => shaped(art, shape)?,
                        Art::Line { reach, pen, arrow } => Art::Line {
                            reach,
                            pen: match shape.stroke {
                                Some(Some(stroke)) => Pen::new(stroke.color, stroke.width),
                                Some(None) => return Err("a line needs its stroke".to_owned()),
                                None => pen,
                            },
                            arrow,
                        },
                    };
                    Appearance::Graphic(Graphic {
                        placement: placed(format, clip.placement_at(at), place)?,
                        art,
                    })
                }
                Source::Footage { .. } => {
                    if !text.is_empty()
                        || !shape.is_empty()
                        || !region.is_empty()
                        || !camera_look.is_empty()
                    {
                        return refuse("text, shape, range or camera");
                    }
                    let treatment = clip
                        .treatment_at(at)
                        .ok_or("this footage has no treatment")?;
                    let mirror = Mirror {
                        horizontal: footage
                            .flip_horizontal
                            .unwrap_or(treatment.mirror.horizontal),
                        vertical: footage.flip_vertical.unwrap_or(treatment.mirror.vertical),
                    };
                    Appearance::Footage(video_editor_project::Treatment {
                        placement: placed(format, treatment.placement, place)?,
                        radius: footage.radius.unwrap_or(treatment.radius),
                        mirror,
                        ..treatment
                    })
                }
                Source::Region(current) => {
                    if !text.is_empty() || !footage.is_empty() || !camera_look.is_empty() {
                        return refuse("text, footage or camera");
                    }
                    let placement = placed(format, clip.placement_at(at), place)?;
                    Appearance::Region(regioned(current.with_placement(placement), region, format)?)
                }
                Source::Camera(_) => {
                    if !text.is_empty()
                        || !shape.is_empty()
                        || !footage.is_empty()
                        || !region.is_empty()
                    {
                        return refuse("text, shape, footage or range");
                    }
                    let current = clip.camera_at(at).ok_or("this camera has no settings")?;
                    Appearance::Camera(camera(current, camera_look, place.zoom, format))
                }
            };
            working.apply(&Edit::Redraw {
                changes: vec![(id, appearance)],
                by: Redraw::Style,
                at,
            })?;
            let animated = working.clip(id).is_animated();
            let named = working.named(id);
            working.note(format!(
                "changed {named}{}",
                match animated {
                    true => format!(
                        "; its animated values were keyed at {}",
                        working.clock().timecode(at)
                    ),
                    false => String::new(),
                }
            ));
            working.show(at);
            Ok(())
        }
        ItemStep::Captions {
            captions,
            look,
            place,
            layer,
        } => captions_on(working, captions, look, place, *layer),
    }
}

trait Empty {
    fn is_empty(&self) -> bool;
}

impl Empty for TextLook {
    fn is_empty(&self) -> bool {
        *self == TextLook::default()
    }
}

impl Empty for ShapeLook {
    fn is_empty(&self) -> bool {
        *self == ShapeLook::default()
    }
}

impl Empty for FootageLook {
    fn is_empty(&self) -> bool {
        *self == FootageLook::default()
    }
}

impl Empty for RegionLook {
    fn is_empty(&self) -> bool {
        self.whole.is_none()
            && self.feather.is_none()
            && self.invert.is_none()
            && self.shape.shape.is_none()
    }
}

impl Empty for CameraLook {
    fn is_empty(&self) -> bool {
        *self == CameraLook::default()
    }
}

fn kind_of(source: &Source) -> &'static str {
    match source {
        Source::Footage { .. } => "footage",
        Source::Graphic(graphic) => match graphic.art {
            Art::Text { .. } => "text",
            Art::Shape { .. } => "a shape",
            Art::Line { .. } => "a line",
        },
        Source::Region(_) => "an effect range",
        Source::Camera(_) => "a camera",
    }
}

fn span_of(working: &Working<'_>, timing: &Timing) -> Parsed<(i64, i64)> {
    let clock = working.clock();
    let start = timing.at.frame(&clock)?;
    let length = match (&timing.until, &timing.length) {
        (Some(until), _) => until.frame(&clock)? - start,
        (None, Some(length)) => length.positive(clock.rate)?,
        (None, None) => (ITEM_SECONDS * clock.rate.per_second()).round() as i64,
    };
    match length > 0 {
        true => Ok((start, length)),
        false => Err("the item would end before it starts".to_owned()),
    }
}

fn insert(working: &mut Working<'_>, timing: &Timing, item: Item, what: &str) -> Parsed<ClipId> {
    let (start, length) = span_of(working, timing)?;
    let layer = timing
        .layer
        .unwrap_or_else(|| working.project.front_layer(start));
    let applied = working.apply(&Edit::Insert {
        item,
        at: start,
        length,
        layer,
    })?;
    let id = applied
        .selected
        .and_then(|selected| selected.first().copied())
        .ok_or("the item was not placed")?;
    working.label(timing.label.as_deref(), id);
    let named = working.named(id);
    working.note(format!("added {what} {named}"));
    working.show(start);
    Ok(id)
}

pub(super) fn placed(format: Format, base: Placement, place: &Place) -> Parsed<Placement> {
    let mut placement = base;
    if let Some(position) = place.position {
        let centred = Placement::at(format, position);
        placement.x = centred.x;
        placement.y = centred.y;
    }
    if let Some(anchor) = place.anchor {
        placement.anchor = anchor;
    }
    if let Some(zoom) = place.zoom {
        if !(Placement::MIN_ZOOM..=Placement::MAX_ZOOM).contains(&zoom) {
            return Err(format!(
                "zoom {}% lies outside {}–{}%",
                zoom * 100.0,
                Placement::MIN_ZOOM * 100.0,
                Placement::MAX_ZOOM * 100.0
            ));
        }
        placement.zoom = zoom;
    }
    if let Some(aspect) = place.aspect {
        placement.aspect = aspect;
    }
    if let Some(rotation) = place.rotation {
        placement.rotation = rotation;
    }
    if let Some(opacity) = place.opacity {
        placement.opacity = opacity;
    }
    if let Some(three_d) = place.three_d {
        placement.three_d = three_d;
    }
    let deep = [place.depth, place.tilt_x, place.tilt_y]
        .iter()
        .any(Option::is_some);
    if deep && !placement.three_d {
        return Err("`depth`, `tilt_x` and `tilt_y` need `three_d` on".to_owned());
    }
    if let Some(depth) = place.depth {
        placement.depth = depth;
    }
    if let Some(tilt) = place.tilt_x {
        placement.tilt_x = tilt;
    }
    if let Some(tilt) = place.tilt_y {
        placement.tilt_y = tilt;
    }
    Ok(placement.checked())
}

fn pen(stroke: &Stroke) -> Pen {
    Pen::new(stroke.color, stroke.width)
}

pub(super) fn lettered(mut lettering: Lettering, look: &TextLook) -> Parsed<Lettering> {
    if let Some(text) = &look.text {
        lettering.text.clone_from(text);
    }
    if let Some(font) = &look.font {
        lettering.font.clone_from(font);
    }
    if let Some(size) = look.size {
        lettering.size = size;
    }
    if let Some(weight) = look.weight {
        lettering.weight = weight;
    }
    if let Some(italic) = look.italic {
        lettering.italic = italic;
    }
    if let Some(color) = look.color {
        lettering.color = color;
    }
    if let Some(align) = look.align {
        lettering.align = align;
    }
    if let Some(wrap) = look.wrap {
        lettering.wrap_width = wrap;
    }
    if let Some(spacing) = look.letter_spacing {
        lettering.letter_spacing = spacing;
    }
    if let Some(spacing) = look.line_spacing {
        lettering.line_spacing = spacing;
    }
    if let Some(outlines) = &look.outlines {
        lettering.outlines = outlines.iter().map(pen).collect();
    }
    if let Some(shadow) = look.shadow {
        lettering.shadow = shadow.map(|shadow| Shadow {
            color: shadow.color,
            offset: shadow.offset,
            blur: shadow.blur,
        });
    }
    if let Some(band) = look.band {
        lettering.band = band.map(|band| Band {
            color: band.color,
            padding: band.padding,
            radius: band.radius,
        });
    }
    lettering.check().map_err(|error| error.to_string())?;
    Ok(lettering)
}

fn outline(look: &ShapeLook, current: Shape) -> Shape {
    let shape = match look.shape {
        Some(kind) => Shape::from(kind),
        None => current,
    };
    match shape {
        Shape::Rectangle { radius } => Shape::Rectangle {
            radius: look.corner.unwrap_or(radius).max(0.0),
        },
        Shape::Polygon { sides } => Shape::Polygon {
            sides: look.sides.unwrap_or(sides).max(3),
        },
        Shape::Star { points, depth } => Shape::Star {
            points: look.points.unwrap_or(points).max(3),
            depth: match depth > 0.0 {
                true => depth,
                false => STAR_DEPTH,
            },
        },
        other => other,
    }
}

fn shaped(art: Art, look: &ShapeLook) -> Parsed<Art> {
    let Art::Shape {
        shape,
        width,
        height,
        look: painted,
    } = art
    else {
        return Err("only shapes take shape fields".to_owned());
    };
    let fill = look.fill.unwrap_or(painted.fill);
    let stroke = match look.stroke {
        Some(stroke) => stroke.map(|stroke| pen(&stroke)),
        None => painted.outline,
    };
    if fill.is_none() && stroke.is_none() {
        return Err("a shape needs a fill or a stroke".to_owned());
    }
    let (width, height) = (look.width.unwrap_or(width), look.height.unwrap_or(height));
    if !(width > 0.0 && height > 0.0) {
        return Err("a shape needs a positive width and height".to_owned());
    }
    Ok(Art::Shape {
        shape: outline(look, shape),
        width,
        height,
        look: Look {
            fill,
            outline: stroke,
        },
    })
}

fn regioned(region: Region, look: &RegionLook, format: Format) -> Parsed<Region> {
    let area = match (look.whole, look.shape.shape, region.area) {
        (Some(true), _, _) => Area::Whole,
        (_, Some(kind), _) => match Area::starting(kind, format) {
            Area::Shape {
                shape,
                width,
                height,
            } => Area::Shape {
                shape: outline(&look.shape, shape),
                width: look.shape.width.unwrap_or(width),
                height: look.shape.height.unwrap_or(height),
            },
            Area::Whole => Area::Whole,
        },
        (
            _,
            None,
            Area::Shape {
                shape,
                width,
                height,
            },
        ) => Area::Shape {
            shape: outline(&look.shape, shape),
            width: look.shape.width.unwrap_or(width),
            height: look.shape.height.unwrap_or(height),
        },
        (_, None, Area::Whole) => {
            if look.shape.width.is_some() || look.shape.height.is_some() {
                return Err("a whole-frame range has no size; give `area` a shape".to_owned());
            }
            Area::Whole
        }
    };
    if let Area::Shape { width, height, .. } = area
        && !(width > 0.0 && height > 0.0)
    {
        return Err("a range needs a positive width and height".to_owned());
    }
    Ok(Region {
        area,
        feather: look.feather.unwrap_or(region.feather).max(0.0),
        inverted: look.invert.unwrap_or(region.inverted),
        ..region
    }
    .checked())
}

fn camera(current: Camera, look: &CameraLook, zoom: Option<f32>, format: Format) -> Camera {
    let centre = format.center();
    Camera {
        interest: look.interest.map_or(current.interest, |interest| {
            Point::new(interest.x - centre.x, interest.y - centre.y)
        }),
        dolly: look.dolly.unwrap_or(current.dolly),
        zoom: look.zoom.or(zoom).unwrap_or(current.zoom),
        roll: look.roll.unwrap_or(current.roll),
        pan: look.pan.unwrap_or(current.pan),
        tilt: look.tilt.unwrap_or(current.tilt),
        angle: look.angle.unwrap_or(current.angle),
    }
    .checked()
}

fn captions_on(
    working: &mut Working<'_>,
    captions: &[Caption],
    look: &TextLook,
    place: &Place,
    layer: Option<usize>,
) -> Parsed<()> {
    let format = working.project.format();
    let clock = working.clock();
    let mut spans = Vec::with_capacity(captions.len());
    for caption in captions {
        let (from, to) = (caption.from.frame(&clock)?, caption.to.frame(&clock)?);
        if to <= from {
            return Err(format!(
                "the caption \"{}\" ends before it starts",
                caption.text
            ));
        }
        spans.push(from..to);
    }
    let mut ordered = spans.clone();
    ordered.sort_by_key(|span| span.start);
    if ordered.windows(2).any(|pair| pair[1].start < pair[0].end) {
        return Err("captions overlap; give each line its own time".to_owned());
    }
    let layer = layer.unwrap_or_else(|| {
        spans
            .iter()
            .map(|span| {
                (span.start..span.end)
                    .step_by(clock.rate.nominal().max(1) as usize)
                    .chain([span.end - 1])
                    .map(|frame| working.project.front_layer(frame))
                    .max()
                    .unwrap_or(0)
            })
            .max()
            .unwrap_or(0)
    });
    let size = (format.height as f32 * CAPTION_SHARE).round();
    let base = Lettering {
        size,
        outlines: vec![Pen::new(
            rikka_types::Color::BLACK,
            video_editor_project::outline_width(size),
        )],
        wrap_width: Some((format.width as f32 * CAPTION_WRAP) as u32),
        ..lettering(format, "")
    };
    let position = Point::new(
        format.width as f32 / 2.0,
        format.height as f32 * CAPTION_LINE,
    );
    let place = Place {
        position: place.position.or(Some(position)),
        ..place.clone()
    };
    let mut made = Vec::with_capacity(captions.len());
    for (caption, span) in captions.iter().zip(spans) {
        let lettering = lettered(
            base.clone(),
            &TextLook {
                text: Some(caption.text.clone()),
                ..look.clone()
            },
        )?;
        let graphic = Graphic::new(Art::text(lettering)).with_placement(placed(
            format,
            Placement::default(),
            &place,
        )?);
        let applied = working.apply(&Edit::Insert {
            item: Item::Graphic(graphic),
            at: span.start,
            length: span.end - span.start,
            layer,
        })?;
        made.extend(applied.selected.unwrap_or_default());
    }
    let layers: std::collections::BTreeSet<usize> = made
        .iter()
        .filter_map(|id| working.project.locate(*id))
        .map(|(layer, _)| layer)
        .collect();
    working.note(format!(
        "added {} caption(s) c{}–c{} on layer(s) {}",
        made.len(),
        made.first().map_or(0, |id| id.number()),
        made.last().map_or(0, |id| id.number()),
        layers
            .iter()
            .map(usize::to_string)
            .collect::<Vec<String>>()
            .join(", ")
    ));
    if let Some(first) = made.first() {
        let start = working.clip(*first).start();
        working.show(start);
    }
    working.selected = made;
    Ok(())
}
