use std::collections::{BTreeMap, BTreeSet};

use glam::{Vec2, Vec3};
use modeler_figure::rotation;
use rikka_gpu::Compute;
use rikka_mesh_build::resampled;
use rikka_mesh_check::Shell;
use rikka_rk3d::{
    ColorStop, Document, ElementRef, Image, ImageFormat, Key, KeyMaker, Outline, Owner, Paint,
    PaintBlend, PaintNode, PaintView, PatternForm, Scope, Shaded, StrokePoint, SurfaceMeasure,
    TextureSlot, TextureUse,
};
use rikka_surface_paint::{Canvas, digest};
use serde::Deserialize;

use crate::Told;
use crate::bench::{Bench, listed};
use crate::joined::Joined;
use crate::look::{reference_bytes, stored};
use crate::sight::SightFrom;
use crate::step::Act;
use crate::value::{Along, Hue, words};

const USUAL_SIZE: u32 = 1024;
const LEAST_SIZE: u32 = 256;
const MOST_SIZE: u32 = 4096;
const BASE: &str = "base";
const ON: &str = "-on";
const MASK: &str = "-mask";
const SNAP: f32 = 0.05;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewAt {
    from: SightFrom,
    center: Vec3,
    width: f32,
    height: Option<f32>,
    distance: Option<f32>,
}

impl ViewAt {
    fn view(self) -> PaintView {
        PaintView {
            center: self.center,
            turn: self.from.turn(),
            width: self.width,
            height: self.height.unwrap_or(self.width),
            distance: self.distance,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum Form {
    Polygon(Vec<Vec2>),
    Ellipse {
        center: Vec2,
        radii: Vec2,
        #[serde(default)]
        angle: f32,
    },
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Measure {
    Openness,
    Curvature,
    Facing,
}

type Stops = Vec<(f32, Hue)>;

fn steep() -> f32 {
    80.0
}

fn soft() -> f32 {
    0.0005
}

fn yes() -> bool {
    true
}

fn one() -> u32 {
    1
}

fn half() -> f32 {
    0.5
}

fn plain() -> f32 {
    1.0
}

/// What a layer or a mask shows.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum Content {
    Color {
        color: Hue,
    },
    Image {
        image: String,
        #[serde(default)]
        follows: bool,
    },
    /// An empty sheet that is drawn on by hand.
    Drawing {},
    Projection {
        image: Option<String>,
        reference: Option<Key>,
        view: Option<ViewAt>,
        #[serde(default = "yes")]
        hidden: bool,
        #[serde(default = "steep")]
        most_angle: f32,
    },
    Shape {
        view: ViewAt,
        outline: Form,
        line: Option<f32>,
        #[serde(default = "yes")]
        closed: bool,
        #[serde(default = "soft")]
        softness: f32,
        color: Hue,
        #[serde(default = "steep")]
        most_angle: f32,
    },
    Stroke {
        points: Vec<Vec3>,
        width: Along,
        #[serde(default)]
        closed: bool,
        #[serde(default = "soft")]
        softness: f32,
        color: Hue,
    },
    Gradient {
        from: Vec3,
        to: Vec3,
        #[serde(default)]
        round: bool,
        colors: Stops,
    },
    Noise {
        size: Vec3,
        #[serde(default = "one")]
        octaves: u32,
        #[serde(default)]
        seed: u32,
        colors: Stops,
    },
    Pattern {
        form: PatternForm,
        #[serde(default)]
        origin: Vec3,
        #[serde(default)]
        turn: Vec3,
        spacing: Vec2,
        #[serde(default = "half")]
        share: f32,
        #[serde(default = "soft")]
        softness: f32,
        first: Hue,
        second: Hue,
        #[serde(default)]
        on_uv: bool,
    },
    Region {
        regions: BTreeSet<Key>,
    },
    Surface {
        measure: Measure,
        direction: Option<Vec3>,
        colors: Stops,
    },
    Ramp {
        colors: Stops,
    },
    Adjust {
        #[serde(default)]
        hue: f32,
        #[serde(default = "plain")]
        saturation: f32,
        #[serde(default = "plain")]
        brightness: f32,
        #[serde(default = "plain")]
        contrast: f32,
        #[serde(default)]
        invert: bool,
    },
}

fn stops(colors: &Stops) -> Told<Vec<ColorStop>> {
    if colors.is_empty() {
        return Err("`colors` needs [share, color] pairs".to_owned());
    }
    let mut stops: Vec<ColorStop> = colors
        .iter()
        .map(|(at, color)| ColorStop {
            at: *at,
            color: color.encoded(),
        })
        .collect();
    stops.sort_by(|a, b| a.at.total_cmp(&b.at));
    Ok(stops)
}

fn surface_of(document: &Document, material: &ElementRef) -> Option<Shell> {
    let mut surface = Joined::default();
    for (_, part) in document.parts_showing(material) {
        let mesh = &part.mesh;
        surface.add(
            mesh.positions.iter().copied(),
            &mesh.triangles().points(mesh),
        );
    }
    surface.shell()
}

struct Easel<'a, 'b> {
    bench: &'a mut Bench<'b>,
    material: &'a ElementRef,
    owner: &'a Owner,
    below: Key,
}

impl Easel<'_, '_> {
    fn image(&mut self, name: &str) -> Told<ElementRef> {
        let image = ElementRef::named(name, self.owner).map_err(words)?;
        let names = rikka_rk3d::ElementNames::Image;
        match self.bench.document.has_element(names, &image) {
            true => Ok(image),
            false => Err(format!("there is no image {image}; add it with image.add")),
        }
    }

    /// An empty image for a drawing.
    fn sheet(&mut self) -> Told<ElementRef> {
        let images = &mut self.bench.materials(self.owner)?.images;
        let mut keys = KeyMaker::with_taken(images.keys());
        let key = keys.make("drawing", "drawing");
        images.insert(key.clone(), plain_image("Drawing", [0; 4])?);
        Ok(ElementRef::owned(self.owner.clone(), key))
    }

    fn borrow_reference(&mut self, reference: &Key) -> Told<(ElementRef, PaintView)> {
        let bytes = reference_bytes(self.bench, reference)?;
        let view = self.bench.supplies.references[reference].view;
        let key = Key::new(format!("reference-{reference}")).map_err(words)?;
        let image = stored(key.as_str(), bytes)?;
        let images = &mut self.bench.materials(self.owner)?.images;
        images.insert(key.clone(), image);
        Ok((ElementRef::owned(self.owner.clone(), key), view))
    }

    fn stroke(&self, points: &[Vec3], width: &Along, closed: bool) -> Told<Vec<StrokePoint>> {
        let count = (points.len() * 4).clamp(8, 96);
        let line = match points.len() {
            0 => return Err("`points` is empty".to_owned()),
            1 => points.to_vec(),
            2 if closed => return Err("a closed stroke needs 3 points".to_owned()),
            _ => resampled(points, count, closed).map_err(words)?,
        };
        let surface = surface_of(&self.bench.document, self.material);
        let last = (line.len().max(2) - 1) as f32;
        Ok(line
            .iter()
            .enumerate()
            .map(|(index, &at)| StrokePoint {
                position: surface
                    .as_ref()
                    .and_then(|surface| surface.touch(at, SNAP))
                    .map_or(at, |touch| touch.at),
                width: width.at(index as f32 / last),
            })
            .collect())
    }

    fn node(&mut self, content: &Content) -> Told<PaintNode> {
        Ok(match content {
            Content::Color { color } => PaintNode::Color {
                color: color.encoded(),
            },
            Content::Image { image, follows } => PaintNode::Image {
                image: self.image(image)?,
                follows: *follows,
            },
            Content::Drawing {} => PaintNode::Image {
                image: self.sheet()?,
                follows: true,
            },
            Content::Projection {
                image,
                reference,
                view,
                hidden,
                most_angle,
            } => {
                let (image, hung) = match (image, reference) {
                    (Some(image), None) => (self.image(image)?, None),
                    (None, Some(reference)) => {
                        let (image, view) = self.borrow_reference(reference)?;
                        (image, Some(view))
                    }
                    _ => return Err("give either `image` or `reference`".to_owned()),
                };
                PaintNode::Projection {
                    image,
                    view: view
                        .map(ViewAt::view)
                        .or(hung)
                        .ok_or("a projected image needs `view`")?,
                    most_angle: *most_angle,
                    hidden: *hidden,
                }
            }
            Content::Shape {
                view,
                outline,
                line,
                closed,
                softness,
                color,
                most_angle,
            } => PaintNode::Shape {
                view: view.view(),
                outline: match outline {
                    Form::Polygon(points) => Outline::Polygon {
                        points: points.clone(),
                        closed: *closed,
                    },
                    Form::Ellipse {
                        center,
                        radii,
                        angle,
                    } => Outline::Ellipse {
                        center: *center,
                        radii: *radii,
                        angle: *angle,
                    },
                },
                line: *line,
                softness: *softness,
                color: color.encoded(),
                most_angle: *most_angle,
            },
            Content::Stroke {
                points,
                width,
                closed,
                softness,
                color,
            } => PaintNode::Stroke {
                points: self.stroke(points, width, *closed)?,
                closed: *closed,
                softness: *softness,
                color: color.encoded(),
            },
            Content::Gradient {
                from,
                to,
                round,
                colors,
            } => PaintNode::Gradient {
                from: *from,
                to: *to,
                round: *round,
                stops: stops(colors)?,
            },
            Content::Noise {
                size,
                octaves,
                seed,
                colors,
            } => PaintNode::Noise {
                size: *size,
                octaves: *octaves,
                seed: *seed,
                stops: stops(colors)?,
            },
            Content::Pattern {
                form,
                origin,
                turn,
                spacing,
                share,
                softness,
                first,
                second,
                on_uv,
            } => PaintNode::Pattern {
                form: *form,
                origin: *origin,
                turn: rotation(*turn),
                spacing: *spacing,
                share: *share,
                softness: *softness,
                first: first.encoded(),
                second: second.encoded(),
                on_uv: *on_uv,
            },
            Content::Region { regions } => PaintNode::Region {
                regions: regions.clone(),
            },
            Content::Surface {
                measure,
                direction,
                colors,
            } => PaintNode::Surface {
                by: match measure {
                    Measure::Openness => SurfaceMeasure::Openness,
                    Measure::Curvature => SurfaceMeasure::Curvature,
                    Measure::Facing => SurfaceMeasure::Facing {
                        direction: direction
                            .and_then(Vec3::try_normalize)
                            .ok_or("facing needs `direction`")?,
                    },
                },
                stops: stops(colors)?,
            },
            Content::Ramp { colors } => PaintNode::Ramp {
                input: self.below.clone(),
                stops: stops(colors)?,
            },
            Content::Adjust {
                hue,
                saturation,
                brightness,
                contrast,
                invert,
            } => PaintNode::Adjust {
                input: self.below.clone(),
                hue: *hue,
                saturation: *saturation,
                brightness: *brightness,
                contrast: *contrast,
                invert: *invert,
            },
        })
    }
}

fn joined(layer: &str, suffix: &str) -> Told<Key> {
    Key::new(format!("{layer}{suffix}")).map_err(words)
}

/// How a layer lies over what is below it.
struct Worn {
    mask: Option<Key>,
    mode: PaintBlend,
    opacity: f32,
    name: String,
    hidden: bool,
}

impl Default for Worn {
    fn default() -> Worn {
        Worn {
            mask: None,
            mode: PaintBlend::Normal,
            opacity: 1.0,
            name: String::new(),
            hidden: false,
        }
    }
}

/// A layer of a painting as people see it.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub key: Key,
    /// Empty when nobody named it.
    pub name: String,
    /// What it shows.
    pub node: PaintNode,
    pub has_mask: bool,
    pub mode: PaintBlend,
    pub opacity: f32,
    pub hidden: bool,
}

impl Layer {
    /// The image that is drawn on by hand.
    #[must_use]
    pub fn drawing(&self) -> Option<&ElementRef> {
        match &self.node {
            PaintNode::Image {
                image,
                follows: true,
            } => Some(image),
            _ => None,
        }
    }
}

/// The layers of one image of a painting from the bottom up, without the ground below them.
#[must_use]
pub fn layers(paint: &Paint, slot: TextureSlot) -> Vec<Layer> {
    let Some(stack) = Stack::of(paint, slot) else {
        return Vec::new();
    };
    let layer = |key: Key| {
        let on = joined(key.as_str(), ON).ok()?;
        let PaintNode::Blend {
            mask,
            mode,
            opacity,
            name,
            hidden,
            ..
        } = paint.nodes.get(&on)?
        else {
            return None;
        };
        Some(Layer {
            node: paint.nodes.get(&key)?.clone(),
            has_mask: mask.is_some(),
            mode: *mode,
            opacity: *opacity,
            name: name.clone(),
            hidden: *hidden,
            key,
        })
    };
    stack.layers.into_iter().filter_map(layer).collect()
}

/// The layers of an image from the bottom up, and what lies under them all.
struct Stack {
    base: Key,
    layers: Vec<Key>,
}

impl Stack {
    fn of(paint: &Paint, slot: TextureSlot) -> Option<Stack> {
        let mut at = paint.outputs.get(&slot)?.clone();
        let mut layers = Vec::new();
        while let Some(layer) = at.as_str().strip_suffix(ON)
            && let Some(PaintNode::Blend { base, .. }) = paint.nodes.get(&at)
        {
            layers.push(Key::new(layer).ok()?);
            at = base.clone();
        }
        layers.reverse();
        Some(Stack { base: at, layers })
    }

    fn link(&self, paint: &mut Paint, slot: TextureSlot) -> Told<()> {
        let mut below = self.base.clone();
        for layer in &self.layers {
            let mask = joined(layer.as_str(), MASK)?;
            for own in [layer, &mask] {
                if let Some(PaintNode::Adjust { input, .. } | PaintNode::Ramp { input, .. }) =
                    paint.nodes.get_mut(own)
                {
                    input.clone_from(&below);
                }
            }
            let on = joined(layer.as_str(), ON)?;
            if let Some(PaintNode::Blend { base, .. }) = paint.nodes.get_mut(&on) {
                *base = below;
            }
            below = on;
        }
        let before = paint.outputs.insert(slot, below.clone());
        if let Some(before) = before {
            for output in paint.outputs.values_mut() {
                if *output == before {
                    output.clone_from(&below);
                }
            }
        }
        Ok(())
    }
}

fn plain_image(name: &str, color: [u8; 4]) -> Told<Image> {
    let png = rikka_image::Image::from_rgba8(1, 1, color.to_vec())
        .and_then(|image| image.encode(rikka_image::Png))
        .map_err(words)?;
    Ok(Image {
        name: name.to_owned(),
        format: ImageFormat::Png,
        bytes: png.into(),
    })
}

fn slot_name(slot: TextureSlot) -> String {
    match serde_json::to_value(slot) {
        Ok(serde_json::Value::String(name)) => name,
        _ => format!("{slot:?}").to_lowercase(),
    }
}

fn split(reference: &ElementRef) -> Told<(Owner, Key)> {
    match &reference.scope {
        Scope::Owner(owner) => Ok((owner.clone(), reference.key.clone())),
        _ => Err(format!("{reference} is no material; write owner#material")),
    }
}

fn named(bench: &mut Bench, name: &str) -> Told<ElementRef> {
    bench.material(&Owner::Body, name)
}

/// Gives every painted slot an image to be painted into, which the painting itself never reads.
fn hang(bench: &mut Bench, reference: &ElementRef) -> Told<()> {
    let (owner, key) = split(reference)?;
    let home = Scope::Owner(owner.clone());
    let Some(paint) = bench.material_mut(reference)?.paint.clone() else {
        return Ok(());
    };
    let read: BTreeSet<ElementRef> = paint
        .nodes
        .values()
        .filter_map(PaintNode::image)
        .map(|image| image.resolved(&home))
        .collect();
    let mut targets: BTreeMap<&Key, ElementRef> = BTreeMap::new();
    for (slot, node) in &paint.outputs {
        let textures = &bench.material_mut(reference)?.textures;
        let known = textures.get(slot).cloned();
        let own = known
            .as_ref()
            .map(|texture| texture.image.resolved(&home))
            .filter(|image| image.scope == home && !read.contains(image));
        let target = match (targets.get(node), own) {
            (Some(target), _) => target.clone(),
            (None, Some(own)) => own,
            (None, None) => {
                let images = &mut bench.materials(&owner)?.images;
                let mut keys = KeyMaker::with_taken(images.keys());
                let image = keys.make(&format!("{key}-{}", slot_name(*slot)), "painting");
                images.insert(image.clone(), plain_image("Unpainted", [255; 4])?);
                ElementRef::owned(owner.clone(), image)
            }
        };
        targets.insert(node, target.clone());
        let mut texture = known
            .filter(|known| known.image.resolved(&home) == target)
            .unwrap_or_else(|| TextureUse::new(target));
        texture.uv.clone_from(&paint.uv);
        bench
            .material_mut(reference)?
            .textures
            .insert(*slot, texture);
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct SetLayer {
    material: String,
    layer: Key,
    slot: Option<TextureSlot>,
    content: Option<Content>,
    mask: Option<Content>,
    blend: Option<PaintBlend>,
    opacity: Option<f32>,
    above: Option<Key>,
    below: Option<Key>,
    name: Option<String>,
    hidden: Option<bool>,
}

/// The larger side of the image a material shows in a slot.
fn extent_of(bench: &mut Bench, reference: &ElementRef, slot: TextureSlot) -> Told<Option<u32>> {
    let (owner, _) = split(reference)?;
    let home = Scope::Owner(owner);
    let Some(texture) = bench.material_mut(reference)?.textures.get(&slot) else {
        return Ok(None);
    };
    let image = texture.image.resolved(&home);
    let Scope::Owner(holder) = &image.scope else {
        return Ok(None);
    };
    let held = bench.materials(holder)?.images.get(&image.key);
    let info = held.and_then(|image| rikka_image::read(&image.bytes[..]).probe().ok());
    Ok(info.map(|info| info.width.max(info.height)))
}

impl SetLayer {
    fn slot(&self) -> TextureSlot {
        self.slot.unwrap_or(TextureSlot::BaseColor)
    }

    fn begun(&self, bench: &mut Bench, reference: &ElementRef) -> Told<Paint> {
        let slot = self.slot();
        let size = extent_of(bench, reference, slot)?.unwrap_or(USUAL_SIZE);
        let material = bench.material_mut(reference)?;
        let mut paint = material.paint.as_deref().cloned().unwrap_or(Paint {
            size: size.clamp(LEAST_SIZE, MOST_SIZE),
            uv: None,
            nodes: Default::default(),
            outputs: Default::default(),
            baked: None,
        });
        if paint.outputs.contains_key(&slot) {
            return Ok(paint);
        }
        let node = match material.textures.get(&slot) {
            Some(texture) => {
                if paint.outputs.is_empty() {
                    paint.uv.clone_from(&texture.uv);
                }
                let plain = TextureUse::new(texture.image.clone());
                let is_moved = (texture.offset, texture.scale, texture.rotation)
                    != (plain.offset, plain.scale, plain.rotation);
                if is_moved || texture.uv != paint.uv {
                    return Err(format!(
                        "the {} picture of {reference} is moved, scaled or on another UV map than the painting; set it without that first, or remove it",
                        slot_name(slot)
                    ));
                }
                PaintNode::Image {
                    image: texture.image.clone(),
                    follows: true,
                }
            }
            None => PaintNode::Color {
                color: glam::Vec4::ONE,
            },
        };
        let base = match slot {
            TextureSlot::BaseColor => Key::new(BASE).map_err(words)?,
            slot => Key::new(format!("{BASE}-{}", slot_name(slot))).map_err(words)?,
        };
        paint.nodes.insert(base.clone(), node);
        paint.outputs.insert(slot, base.clone());
        let is_toon = matches!(material.shading, Shaded::Toon(_));
        if slot == TextureSlot::BaseColor
            && is_toon
            && !paint.outputs.contains_key(&TextureSlot::Shade)
            && !material.textures.contains_key(&TextureSlot::Shade)
        {
            paint.outputs.insert(TextureSlot::Shade, base);
        }
        Ok(paint)
    }
}

impl Act for SetLayer {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let name = self.layer.as_str();
        if name.starts_with(BASE) || name.ends_with(ON) || name.ends_with(MASK) {
            return Err(format!(
                "`layer` may not start with {BASE} or end with {ON} or {MASK}"
            ));
        }
        let reference = named(bench, &self.material)?;
        let (owner, _) = split(&reference)?;
        let slot = self.slot();
        let mut paint = self.begun(bench, &reference)?;
        let mut stack = Stack::of(&paint, slot).ok_or("the painting has no such image")?;
        let (on, mask_key) = (joined(name, ON)?, joined(name, MASK)?);
        let known = match paint.nodes.get(&on) {
            Some(PaintNode::Blend {
                mask,
                mode,
                opacity,
                name,
                hidden,
                ..
            }) => Some(Worn {
                mask: mask.clone(),
                mode: *mode,
                opacity: *opacity,
                name: name.clone(),
                hidden: *hidden,
            }),
            _ => None,
        };
        if known.is_some() && !stack.layers.contains(&self.layer) {
            return Err(format!(
                "\"{name}\" is a layer of another image of this material; choose another name"
            ));
        }
        let mut easel = Easel {
            bench,
            material: &reference,
            owner: &owner,
            below: stack.base.clone(),
        };
        let replaced = match &self.content {
            Some(content) => {
                let node = easel.node(content)?;
                paint.nodes.insert(self.layer.clone(), node)
            }
            None if known.is_none() => return Err("a new layer needs `content`".to_owned()),
            None => None,
        };
        if let Some(mask) = &self.mask {
            let node = easel.node(mask)?;
            paint.nodes.insert(mask_key.clone(), node);
        }
        let is_new = known.is_none();
        let known = known.unwrap_or_default();
        paint.nodes.insert(
            on,
            PaintNode::Blend {
                base: stack.base.clone(),
                top: self.layer.clone(),
                mask: self.mask.as_ref().map(|_| mask_key).or(known.mask),
                mode: self.blend.unwrap_or(known.mode),
                opacity: self.opacity.unwrap_or(known.opacity).clamp(0.0, 1.0),
                name: self.name.clone().unwrap_or(known.name),
                hidden: self.hidden.unwrap_or(known.hidden),
            },
        );
        let is_placed = self.above.is_some() || self.below.is_some();
        if is_new || is_placed {
            stack.layers.retain(|layer| *layer != self.layer);
            let find = |layer: &Key| {
                stack
                    .layers
                    .iter()
                    .position(|known| known == layer)
                    .ok_or_else(|| {
                        format!(
                            "there is no layer \"{layer}\"; from the bottom there are {}",
                            listed(&stack.layers)
                        )
                    })
            };
            let at = match (&self.above, &self.below) {
                (Some(above), None) => find(above)? + 1,
                (None, Some(below)) => find(below)?,
                (None, None) => stack.layers.len(),
                _ => return Err("give either `above` or `below`".to_owned()),
            };
            stack.layers.insert(at, self.layer.clone());
        }
        stack.link(&mut paint, slot)?;
        bench.material_mut(&reference)?.paint = Some(Box::new(paint));
        hang(bench, &reference)?;
        forget(bench, &reference, replaced)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RemoveLayer {
    material: String,
    layer: Key,
}

impl Act for RemoveLayer {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let reference = named(bench, &self.material)?;
        let mut paint = bench
            .material_mut(&reference)?
            .paint
            .as_deref()
            .cloned()
            .ok_or_else(|| format!("{reference} is not painted"))?;
        let slots: Vec<TextureSlot> = paint.outputs.keys().copied().collect();
        let mut found = false;
        for slot in slots {
            let Some(mut stack) = Stack::of(&paint, slot) else {
                continue;
            };
            let before = stack.layers.len();
            stack.layers.retain(|layer| *layer != self.layer);
            if stack.layers.len() < before {
                found = true;
                stack.link(&mut paint, slot)?;
            }
        }
        if !found {
            return Err(format!("{reference} has no layer \"{}\"", self.layer));
        }
        let removed = paint.nodes.remove(&self.layer);
        paint.nodes.remove(&joined(self.layer.as_str(), ON)?);
        paint.nodes.remove(&joined(self.layer.as_str(), MASK)?);
        bench.material_mut(&reference)?.paint = Some(Box::new(paint));
        hang(bench, &reference)?;
        forget(bench, &reference, removed)
    }
}

/// Drops the image of a layer that is gone, when it was drawn by hand and nothing else shows it.
fn forget(bench: &mut Bench, reference: &ElementRef, gone: Option<PaintNode>) -> Told<()> {
    let Some(PaintNode::Image {
        image: sheet,
        follows: true,
    }) = gone
    else {
        return Ok(());
    };
    let (owner, _) = split(reference)?;
    let home = Scope::Owner(owner);
    let sheet = sheet.resolved(&home);
    let Scope::Owner(holder) = &sheet.scope else {
        return Ok(());
    };
    let document = &bench.document;
    let is_shown = document.owners().any(|owner| {
        let home = Scope::Owner(owner.clone());
        let materials = document.materials_of(&owner).into_iter();
        materials
            .flat_map(|held| held.materials.values())
            .flat_map(rikka_rk3d::Material::images)
            .any(|image| image.resolved(&home) == sheet)
    });
    if !is_shown {
        bench.materials(holder)?.images.remove(&sheet.key);
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct SetPainting {
    material: String,
    size: Option<u32>,
    uv: Option<Key>,
}

impl Act for SetPainting {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let reference = named(bench, &self.material)?;
        let paint = bench
            .material_mut(&reference)?
            .paint
            .as_deref_mut()
            .ok_or_else(|| format!("{reference} has no paint.layer yet"))?;
        if let Some(size) = self.size {
            if !(1..=MOST_SIZE).contains(&size) {
                return Err(format!("`size` goes from 1 to {MOST_SIZE}"));
            }
            paint.size = size;
        }
        paint.uv = self.uv.clone().or(paint.uv.take());
        hang(bench, &reference)
    }
}

/// Every painted material.
fn painted(document: &Document) -> Vec<(Owner, Key)> {
    let mut painted = Vec::new();
    for owner in document.owners() {
        let materials = document.materials_of(&owner).map(|held| &held.materials);
        for (key, material) in materials.into_iter().flatten() {
            if material.paint.is_some() {
                painted.push((owner.clone(), key.clone()));
            }
        }
    }
    painted
}

/// Paints every image whose painting changed, and answers which materials those were.
pub fn bake(document: &mut Document, compute: &Compute) -> Told<Vec<ElementRef>> {
    let mut done = Vec::new();
    for (owner, key) in painted(document) {
        let reference = ElementRef::owned(owner.clone(), key.clone());
        let home = Scope::Owner(owner.clone());
        let paint = document
            .materials_of(&owner)
            .and_then(|held| held.materials.get(&key)?.paint.as_deref());
        let Some(paint) = paint else {
            continue;
        };
        let refused =
            |error: rikka_surface_paint::Error| format!("{reference} cannot be painted: {error}");
        let digest = digest(document, &reference, &home, paint).map_err(refused)?;
        if paint.baked == Some(digest) {
            continue;
        }
        let canvas = match Canvas::new(document, &reference, paint) {
            Ok(canvas) => canvas,
            Err(rikka_surface_paint::Error::Unused) => continue,
            Err(error) => return Err(refused(error)),
        };
        let images = canvas
            .bake(compute, document, &home, paint)
            .map_err(refused)?;
        let Some(materials) = document.materials_mut(&owner) else {
            continue;
        };
        let Some(material) = materials.materials.get_mut(&key) else {
            continue;
        };
        let mut written = BTreeSet::new();
        for (slot, picture) in images {
            let Some(texture) = material.textures.get(&slot) else {
                continue;
            };
            let key = texture.image.key.clone();
            if !written.insert(key.clone()) {
                continue;
            }
            let png = rikka_image::Image::from_rgba8(picture.size, picture.size, picture.rgba)
                .and_then(|image| image.encode(rikka_image::Png))
                .map_err(words)?;
            let image = Image {
                name: format!("{} {}", material.name, slot_name(slot)),
                format: ImageFormat::Png,
                bytes: png.into(),
            };
            materials.images.insert(key, image);
        }
        if let Some(paint) = &mut material.paint {
            paint.baked = Some(digest);
        }
        done.push(reference);
    }
    Ok(done)
}
