use rikka_nt_motion::area::{around as joined, grown, is_empty, overlap};
use rikka_nt_motion::{Space, Way};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use rikka_nt_kernel::subsystem::ObjectRef;

use super::animation::Moment;
use super::brushes;
use super::calls::{Target, WindowPicture};
use super::effects::DEVIATIONS_SEEN;
use super::filters::{Filter, blurred};
use super::layout::Placement;
use super::outlines;
use super::picture::{Bitmap, Blend, Fill, Item, Part, Picture, Piece, Shape, Source};
use super::primitives::{self, Rectangle};
use super::resources::{Node, Property, Resource, kind, visual};
use super::shapes;
use super::stage::{corner_radius, room_of};
use super::surroundings::{Patch, Surroundings, Tree, gathered, painted};
use super::transforms::space_of;
use crate::swapchain::ShownWindow;

#[derive(Debug)]
pub(super) struct Content {
    pub(super) target: Arc<Target>,
    pub(super) room: [u32; 2],
    pub(super) items: Vec<Item>,
    pub(super) below: [f32; 4],
    pub(super) windows: Vec<ShownWindow>,
}

pub(super) fn window_of(target: &Resource) -> Option<Arc<Target>> {
    target
        .object
        .as_ref()
        .and_then(ObjectRef::downcast::<Target>)
        .filter(|target| !target.is_gone.load(Ordering::Acquire))
}

pub(super) fn content(target: &Resource, moment: &Moment) -> Option<Content> {
    let shown_in = window_of(target)?;
    let room = room_of(shown_in.window);
    let mut items = Vec::new();
    if let Some(root) = target.reference(visual::OWN) {
        let tree = Tree {
            root: root.clone(),
            room,
        };
        let mut around = Surroundings::of_tree(Arc::new(tree));
        let whole = around.room;
        let radius = corner_radius(shown_in.window);
        if radius > 0.0 {
            around.cut(whole, [[radius; 2]; 4]);
        }
        collect(root, &around, moment, &mut items);
    }
    Some(Content {
        target: shown_in,
        room,
        items,
        below: moment.take_below(),
        windows: moment.take_windows(),
    })
}

fn placed(visual: &Resource, around: &Surroundings, moment: &Moment) -> (Space, [f32; 2]) {
    const EFFECT_TRANSFORM: u32 = 3;
    let pair = |own: u32, relative: u32| {
        let own: [f32; 2] = visual.parts(own, [0.0; 2], moment);
        let relative: [f32; 2] = visual.parts(relative, [0.0; 2], moment);
        [0, 1].map(|side| own[side] + relative[side] * around.size[side])
    };
    let size = pair(visual::SIZE, visual::RELATIVE_SIZE);
    let [x, y] = pair(visual::OFFSET, visual::RELATIVE_OFFSET);
    let [_, _, depth] = visual.parts(visual::OFFSET, [0.0; 3], moment);
    let own = match visual.numbers(visual::MATRIX) {
        Some(matrix) => Space(matrix),
        None => space_of(visual.reference(visual::TRANSFORM), size, moment),
    };
    let turned = effect_group(visual).map_or(Space::NONE, |group| {
        space_of(group.read().reference(EFFECT_TRANSFORM), size, moment)
    });
    let space = turned
        .then(&own)
        .then(&Space::offset([x, y, depth]))
        .then(&leader_space(visual, around, moment).unwrap_or(around.space));
    (space, size)
}

fn leader_space(visual: &Resource, around: &Surroundings, moment: &Moment) -> Option<Space> {
    let leader = visual
        .reference(visual::LEADER)
        .or_else(|| visual.reference(visual::OTHER_LEADER))
        .filter(|leader| kind::is_visual(leader.read().kind))?;
    let tree = around.tree.as_ref()?;
    let ground = Surroundings::of_tree(tree.clone());
    let space = moment.deeper(|| found_space(&tree.root, leader, &ground, moment))?;
    Some(space.then(&around.from_tree))
}

fn found_space(
    visual: &Node,
    wanted: &Node,
    around: &Surroundings,
    moment: &Moment,
) -> Option<Space> {
    let is_wanted = Arc::ptr_eq(visual, wanted);
    let visual = visual.read();
    let (space, size) = placed(&visual, around, moment);
    if is_wanted {
        return Some(space);
    }
    let here = Surroundings {
        space,
        size,
        ..around.clone()
    };
    let mut below = visual.children.iter();
    below.find_map(|child| found_space(child, wanted, &here, moment))
}

fn effect_group(visual: &Resource) -> Option<&Node> {
    visual
        .reference(visual::EFFECT)
        .filter(|effect| effect.read().kind == kind::EFFECT_GROUP)
}

struct Finish<'visual> {
    opacity: f32,
    blend: Blend,
    effect: Option<&'visual Node>,
    clip: Option<&'visual Node>,
}

impl<'visual> Finish<'visual> {
    fn of(visual: &'visual Resource, moment: &Moment) -> Self {
        const GROUP_OPACITY: u32 = 1;
        const GROUP_MODE: u32 = 2;
        const INVERT: i64 = 1;
        const LEAST: i64 = 2;
        let group = effect_group(visual).map(|group| group.read());
        let dimmed = group
            .as_ref()
            .map_or(1.0, |group| group.number(GROUP_OPACITY, 1.0, moment));
        let own_mode = visual.integer(visual::COMPOSITE_MODE);
        let group_mode = group.as_ref().and_then(|group| group.integer(GROUP_MODE));
        let mode = own_mode
            .into_iter()
            .chain(group_mode)
            .find(|mode| *mode > 0);
        Self {
            opacity: visual.number(visual::OPACITY, 1.0, moment).clamp(0.0, 1.0) * dimmed,
            blend: match mode {
                Some(INVERT) => Blend::Invert,
                Some(LEAST) => Blend::Least,
                _ => Blend::Over,
            },
            effect: visual
                .reference(visual::EFFECT)
                .filter(|effect| effect.read().kind != kind::EFFECT_GROUP),
            clip: visual
                .reference(visual::CLIP)
                .filter(|clip| clip.read().kind == kind::GEOMETRIC_CLIP),
        }
    }

    fn is_plain(&self) -> bool {
        self.opacity >= 1.0
            && self.blend == Blend::Over
            && self.effect.is_none()
            && self.clip.is_none()
    }

    fn apply(&self, mut own: Vec<Item>, here: &Surroundings, moment: &Moment) -> Vec<Item> {
        if own.is_empty() || self.is_plain() {
            return own;
        }
        if self.effect.is_none() && self.clip.is_none() && own.len() == 1 {
            own[0].fade(self.opacity);
            if self.blend == Blend::Over {
                return own;
            }
        } else {
            let Some(shape) = self.joined(own, here, moment) else {
                return Vec::new();
            };
            own = vec![Item::Shape(shape)];
        }
        own.into_iter()
            .map(|item| {
                let shape = item.into_shape();
                Item::Shape(Shape {
                    blend: self.blend,
                    ..shape
                })
            })
            .collect()
    }

    fn joined(&self, own: Vec<Item>, here: &Surroundings, moment: &Moment) -> Option<Shape> {
        let effect = self.effect.map(|effect| effect.read());
        let reach = effect
            .as_ref()
            .map_or(0.0, |effect| reach_of(effect, here, moment));
        let (mut picture, mut area) = gathered(own, grown(here.room, reach))?;
        if let Some(effect) = &effect {
            (picture, area) = seen_through(effect, picture, area, here, moment);
        }
        let mut shape = Shape::of(picture, area, self.opacity);
        if let Some(clip) = self.clip {
            const GEOMETRY: u32 = 5;
            let clip = clip.read();
            let geometry = clip.reference(GEOMETRY)?;
            let (mask, covered) = shapes::covered(&clip, &geometry.read(), here, moment)?;
            let mut fill = Fill::picture(mask, covered);
            if let Some(piece) = &mut fill.piece {
                piece.is_alone = true;
            }
            shape.mask = Some(fill);
            shape.clip = overlap(shape.clip, covered);
        }
        Some(shape)
    }
}

pub(super) fn entered(
    visual: &Resource,
    around: &Surroundings,
    moment: &Moment,
) -> Option<Surroundings> {
    if visual.integer(visual::IS_VISIBLE) == Some(0) {
        return None;
    }
    let (space, size) = placed(visual, around, moment);
    let mut here = Surroundings {
        space,
        size,
        is_nearest: match visual.integer(visual::INTERPOLATION) {
            Some(mode) if mode >= 0 => mode == 0,
            _ => around.is_nearest,
        },
        is_hard: match visual.integer(visual::EDGES) {
            Some(mode) if mode >= 0 => mode == 1,
            _ => around.is_hard,
        },
        ..around.clone()
    };
    if visual.integer(visual::BACK_FACE) == Some(1) && here.way().is_turned_over() {
        return None;
    }
    if let Some((area, radii)) = clip_of(visual, size, moment) {
        here.cut(area, radii);
        if here.is_hidden() {
            return None;
        }
    }
    Some(here)
}

fn collect(visual: &Node, around: &Surroundings, moment: &Moment, items: &mut Vec<Item>) {
    let visual = visual.read();
    let finish = Finish::of(&visual, moment);
    if finish.opacity <= 0.0 {
        return;
    }
    let Some(here) = entered(&visual, around, moment) else {
        return;
    };
    let mut own = Vec::new();
    if visual.kind == kind::LAYER_VISUAL {
        collect_layer(&visual, &here, moment, &mut own);
    } else {
        collect_own(&visual, &here, moment, &mut own);
        for child in &visual.children {
            collect(child, &here, moment, &mut own);
        }
    }
    items.extend(finish.apply(own, &here, moment));
}

pub(super) fn collect_own(
    visual: &Resource,
    here: &Surroundings,
    moment: &Moment,
    items: &mut Vec<Item>,
) {
    if let Some(content) = visual.reference(visual::CONTENT) {
        collect_content(&content.read(), here, moment, items);
    }
    let [width, height] = here.size;
    let area = [0.0, 0.0, width, height];
    match visual.kind {
        kind::SPRITE_VISUAL => {
            let brush = visual.reference(visual::OWN).map(|brush| brush.read());
            if let Some(shadow) = visual.reference(visual::SECOND_OWN) {
                let shadow = shadow.read();
                let mask = |whole: [f32; 4], density: f32| {
                    let patches = match (&brush, shadow.integer(SHADOW_POLICY)) {
                        (Some(brush), Some(1)) => brushes::patches(brush, area, here, moment),
                        _ => vec![Patch::of_color(area, [1.0; 4])],
                    };
                    painted(patches, whole, density)
                };
                collect_shadow(&shadow, area, here, moment, &mask, items);
            }
            if let Some(brush) = &brush {
                let patches = brushes::patches(brush, area, here, moment);
                items.extend(patches.into_iter().map(|patch| here.shape(patch)));
            }
        }
        kind::SHAPE_VISUAL => shapes::collect(visual, here, moment, items),
        _ => {
            if let Some(root) = visual.tree() {
                collect(root, here, moment, items);
            }
        }
    }
}

const SHADOW_POLICY: u32 = 6;

fn collect_shadow(
    shadow: &Resource,
    area: [f32; 4],
    here: &Surroundings,
    moment: &Moment,
    cast: &dyn Fn([f32; 4], f32) -> Arc<Picture>,
    items: &mut Vec<Item>,
) {
    const RADIUS: u32 = 1;
    const COLOR: u32 = 2;
    const MASK: u32 = 3;
    const OFFSET: u32 = 4;
    const OPACITY: u32 = 5;
    const USUAL_RADIUS: f32 = 9.0;
    let radius = shadow.number(RADIUS, USUAL_RADIUS, moment).max(0.0);
    let [r, g, b, alpha] = shadow.parts(COLOR, [0.0, 0.0, 0.0, 1.0], moment);
    let alpha = alpha * shadow.number(OPACITY, 1.0, moment);
    if alpha <= 0.0 {
        return;
    }
    let [x, y, _] = shadow.parts(OFFSET, [0.0; 3], moment);
    let whole = grown(area, radius.ceil());
    let density = here.density();
    let mask = match shadow.reference(MASK) {
        Some(mask) => {
            let patches = brushes::patches(&mask.read(), area, here, moment);
            painted(patches, whole, density)
        }
        None => cast(whole, density),
    };
    let deviation = radius / DEVIATIONS_SEEN * density;
    let mask = blurred(mask, deviation, [0.0, 0.0, 1.0, 1.0]);
    let moved = [whole[0] + x, whole[1] + y, whole[2] + x, whole[3] + y];
    items.push(here.shape(Patch {
        mask: Some(Fill::picture(mask, moved)),
        ..Patch::of_color(moved, [r, g, b, alpha])
    }));
}

fn collect_layer(visual: &Resource, here: &Surroundings, moment: &Moment, items: &mut Vec<Item>) {
    let [width, height] = here.size;
    let area = [0.0, 0.0, width, height];
    let density = here.density();
    let layer = |whole: [f32; 4]| {
        let (extent, scale) = super::surroundings::texels(whole, density);
        let space = Space::offset([-whole[0], -whole[1], 0.0])
            .then(&Space::scaled([scale[0], scale[1], 1.0], [0.0; 3]));
        let room = [0.0, 0.0, extent[0] as f32, extent[1] as f32];
        let mut inside = Surroundings {
            is_nearest: here.is_nearest,
            is_hard: here.is_hard,
            tree: here.tree.clone(),
            from_tree: here.space.inverted().map_or(here.from_tree, |back| {
                here.from_tree.then(&back).then(&space)
            }),
            ..Surroundings::of_target(space, here.size, room)
        };
        inside.cut(area, [[0.0; 2]; 4]);
        let mut own = Vec::new();
        for child in &visual.children {
            collect(child, &inside, moment, &mut own);
        }
        let shapes = own.into_iter().map(Item::into_shape).collect();
        Picture::ground(extent, shapes)
    };
    if let Some(shadow) = visual.reference(visual::SECOND_OWN) {
        let cast = |whole: [f32; 4], _: f32| layer(whole);
        collect_shadow(&shadow.read(), area, here, moment, &cast, items);
    }
    let effect = visual.reference(visual::OWN).map(|effect| effect.read());
    let patch = match &effect {
        Some(effect) if effect.kind == kind::EFFECT_BRUSH => {
            brushes::effect(effect, area, here, moment, &|whole| Some(layer(whole)))
        }
        _ => None,
    };
    if let Some(patch) = patch {
        items.push(here.shape(patch));
    } else if here.way().is_upright() {
        let mut inside = here.clone();
        inside.cut(area, [[0.0; 2]; 4]);
        for child in &visual.children {
            collect(child, &inside, moment, items);
        }
    } else {
        let patch = Patch::of_fill(area, Fill::picture(layer(area), area));
        items.push(here.shape(patch));
    }
}

fn reach_of(effect: &Resource, here: &Surroundings, moment: &Moment) -> f32 {
    const GAUSSIAN_BLUR: u32 = 62;
    if effect.kind == GAUSSIAN_BLUR {
        effect.number(4, 0.0, moment) * here.density() * DEVIATIONS_SEEN
    } else {
        0.0
    }
}

fn seen_through(
    effect: &Resource,
    picture: Arc<Picture>,
    area: [f32; 4],
    here: &Surroundings,
    moment: &Moment,
) -> (Arc<Picture>, [f32; 4]) {
    const BRIGHTNESS: u32 = 16;
    const COLOR_MATRIX: u32 = 24;
    const GAUSSIAN_BLUR: u32 = 62;
    const HUE: u32 = 81;
    const SATURATION: u32 = 136;
    const FIRST: u32 = 4;
    let number = |usual: f32| effect.number(FIRST, usual, moment);
    let filter = match effect.kind {
        GAUSSIAN_BLUR => {
            let reach = reach_of(effect, here, moment).ceil();
            let whole = grown(area, reach);
            let shape = Shape::of(picture, area, 1.0);
            let extent = [whole[2] - whole[0], whole[3] - whole[1]].map(|len| len as u32);
            let deviation = number(0.0) * here.density();
            let wide = Picture::part(extent, vec![shape], [whole[0], whole[1]]);
            return (blurred(wide, deviation, [0.0, 0.0, 1.0, 1.0]), whole);
        }
        SATURATION => Filter::saturation(number(0.5)),
        HUE => Filter::hue(number(0.0).to_radians()),
        COLOR_MATRIX => {
            let mut rows: [f32; 20] = effect.numbers(FIRST).unwrap_or_else(|| {
                std::array::from_fn(|index| f32::from(u8::from(index < 16 && index % 5 == 0)))
            });
            for (property, element) in (7..).zip(&mut rows) {
                *element = effect.number(property, *element, moment);
            }
            Filter::Matrix {
                rows,
                is_multiplied: effect.integer(5) == Some(2),
                is_clamped: effect.integer(6) == Some(1),
            }
        }
        BRIGHTNESS => {
            let white: [f32; 2] = [6, 7].map(|property| effect.number(property, 1.0, moment));
            let black: [f32; 2] = [8, 9].map(|property| effect.number(property, 0.0, moment));
            let slope = (white[1] - black[1]) / (white[0] - black[0]).max(f32::MIN_POSITIVE);
            let offset = black[1] - black[0] * slope;
            let mut rows = [0.0; 20];
            for channel in 0..3 {
                rows[channel * 5] = slope;
                rows[16 + channel] = offset;
            }
            rows[15] = 1.0;
            Filter::Matrix {
                rows,
                is_multiplied: false,
                is_clamped: true,
            }
        }
        kind => {
            tracing::debug!(kind, "effect of visual is not shown");
            return (picture, area);
        }
    };
    (filter.of(vec![picture]), area)
}

fn collect_content(
    content: &Resource,
    around: &Surroundings,
    moment: &Moment,
    items: &mut Vec<Item>,
) {
    match content.kind {
        kind::WINDOW_PICTURE => {
            let picture =
                { content.object.as_ref() }.and_then(ObjectRef::downcast::<WindowPicture>);
            let corner = around.way().apply_to_point([0.0; 2]);
            if let (Some(picture), Some(corner)) = (picture, corner) {
                moment.show_window(ShownWindow {
                    window: picture.window,
                    corner: corner.map(|side| side.round() as i32),
                    clip: around.clip.map(|edge| edge.round() as i32),
                });
            }
        }
        kind::SURFACE_BITMAP | kind::DYNAMIC_TEXTURE => {
            let Some(bitmap) = bitmap_of(content) else {
                return;
            };
            let way = bitmap
                .surface
                .own_way()
                .map_or(around.way(), |own| own.then(around.way()));
            let shows_as_it_is = bitmap.shows_as_it_is();
            let part = Part {
                bitmap,
                placement: Placement {
                    way,
                    clip: around.clip,
                    opacity: 1.0,
                },
            };
            if shows_as_it_is && way.is_upright() && around.clips.is_empty() {
                items.push(Item::Part(part));
                return;
            }
            items.push(Item::Shape(Shape {
                is_smooth: [!around.is_hard; 4],
                is_nearest: around.is_nearest,
                clips: around.clips.clone(),
                ..part.into_shape()
            }));
        }
        kind::PRIMITIVES => {
            for (rectangle, patch) in primitive_patches(content) {
                let Item::Shape(shape) = around.shape(patch) else {
                    continue;
                };
                items.push(Item::Shape(Shape {
                    way: Way::flat(rectangle.way).then(around.way()),
                    is_smooth: rectangle.has_edge,
                    ..shape
                }));
            }
        }
        kind::COLOR_BRUSH | kind::SURFACE_BRUSH | kind::VISUAL_SURFACE => {
            let [width, height] = around.size;
            let area = [0.0, 0.0, width, height];
            let patches = brushes::patches(content, area, around, moment);
            items.extend(patches.into_iter().map(|patch| around.shape(patch)));
        }
        kind => tracing::debug!(kind, "content of visual is not shown"),
    }
}

fn rectangles_of(group: &Resource) -> Vec<Rectangle> {
    const SECTION: u32 = 2;
    const START: u32 = 3;
    const LEN: u32 = 4;
    group
        .shared_bytes(SECTION, START, LEN)
        .map(|bytes| primitives::read(&bytes))
        .unwrap_or_default()
}

fn primitive_patches(group: &Resource) -> Vec<(Rectangle, Patch)> {
    const SURFACES: u32 = 0;
    let bitmaps: Vec<_> = group
        .references(SURFACES)
        .iter()
        .map(|bitmap| bitmap_of(&bitmap.read()))
        .collect();
    let fill = |fill: Option<primitives::Fill>| match fill {
        Some(fill) => bitmaps.get(fill.surface).cloned().flatten().map(|bitmap| {
            Some(Fill {
                source: Source::Surface(bitmap),
                piece: Some(Piece {
                    way: fill.way,
                    bounds: fill.bounds,
                    is_alone: false,
                    is_in_texels: false,
                }),
            })
        }),
        None => Some(None),
    };
    rectangles_of(group)
        .into_iter()
        .filter_map(|rectangle| {
            let (paint, mask) = (fill(rectangle.paint)?, fill(rectangle.mask)?);
            let patch = Patch {
                paint,
                mask,
                ..Patch::of_color(rectangle.area, rectangle.color)
            };
            Some((rectangle, patch))
        })
        .collect()
}

pub(super) fn natural_size(surface: &Resource, moment: &Moment) -> Option<[f32; 2]> {
    const BOUNDS: u32 = 6;
    const SOURCE_SIZE: u32 = 2;
    let size = match surface.kind {
        kind::PRIMITIVES => {
            let [left, top, right, bottom] = surface.numbers(BOUNDS).unwrap_or_else(|| {
                rectangles_of(surface)
                    .iter()
                    .map(|rectangle| Way::flat(rectangle.way).apply_to(rectangle.area))
                    .reduce(joined)
                    .unwrap_or_default()
            });
            [right - left.min(0.0), bottom - top.min(0.0)]
        }
        kind::VISUAL_SURFACE => surface.parts(SOURCE_SIZE, [0.0; 2], moment),
        _ => bitmap_of(surface)?.surface.extent()?.map(|len| len as f32),
    };
    size.iter().all(|len| *len > 0.0).then_some(size)
}

fn drawn_by_primitives(group: &Resource, area: [f32; 4], density: f32) -> Vec<Patch> {
    let patches: Vec<_> = primitive_patches(group)
        .into_iter()
        .map(|(rectangle, patch)| (Way::flat(rectangle.way), patch))
        .collect();
    if patches.iter().all(|(way, _)| way.is_upright()) {
        return patches
            .into_iter()
            .filter_map(|(way, patch)| brushes::placed(patch, way, area))
            .collect();
    }
    let bounds = patches
        .iter()
        .map(|(way, patch)| way.apply_to(patch.area))
        .reduce(joined)
        .unwrap_or_default();
    let seen = overlap(bounds, area);
    if is_empty(seen) {
        return Vec::new();
    }
    let (extent, [across, down]) = super::surroundings::texels(seen, density);
    let onto_picture = Way::offset(-seen[0], -seen[1]).then(Way::scaled(across, down));
    let size = [seen[2] - seen[0], seen[3] - seen[1]];
    let flat = Surroundings::of_target(Space::NONE, size, seen);
    let shapes = patches
        .into_iter()
        .map(|(way, patch)| Shape {
            way: way.then(onto_picture),
            ..flat.shape(patch).into_shape()
        })
        .collect();
    let picture = Picture::ground(extent, shapes);
    vec![Patch::of_fill(seen, Fill::picture(picture, seen))]
}

pub(super) fn content_of_surface(
    surface: &Resource,
    area: [f32; 4],
    around: &Surroundings,
    moment: &Moment,
) -> Vec<Patch> {
    const VISUAL: u32 = 0;
    const SOURCE_OFFSET: u32 = 1;
    match surface.kind {
        kind::PRIMITIVES => drawn_by_primitives(surface, area, around.density()),
        kind::VISUAL_SURFACE => {
            let Some(shown) = surface.reference(VISUAL) else {
                return Vec::new();
            };
            let [x, y] = surface.parts(SOURCE_OFFSET, [0.0; 2], moment);
            let size = [area[2] - area[0], area[3] - area[1]];
            let density = around.density();
            let (extent, scale) = super::surroundings::texels(area, density);
            let space = {
                let shown = shown.read();
                let around = Surroundings::of_target(Space::NONE, size, area);
                let (own, _) = placed(&shown, &around, moment);
                own.inverted().unwrap_or(Space::NONE)
            }
            .then(&Space::offset([-x - area[0], -y - area[1], 0.0]))
            .then(&Space::scaled([scale[0], scale[1], 1.0], [0.0; 3]));
            let room = [0.0, 0.0, extent[0] as f32, extent[1] as f32];
            let inside = Surroundings::of_target(space, size, room);
            let mut items = Vec::new();
            let is_new = moment.enter(|| collect(shown, &inside, moment, &mut items));
            if is_new.is_none() {
                return Vec::new();
            }
            let shapes = items.into_iter().map(Item::into_shape).collect();
            let picture = Picture::ground(extent, shapes);
            vec![Patch::of_fill(area, Fill::picture(picture, area))]
        }
        _ => bitmap_of(surface)
            .map(|bitmap| {
                Patch::of_fill(
                    area,
                    Fill {
                        source: Source::Surface(bitmap),
                        piece: Some(Piece::onto(area)),
                    },
                )
            })
            .into_iter()
            .collect(),
    }
}

fn clip_of(
    visual: &Resource,
    size: [f32; 2],
    moment: &Moment,
) -> Option<([f32; 4], [[f32; 2]; 4])> {
    if let Some(clip) = visual.reference(visual::CLIP) {
        let clip = clip.read();
        if clip.kind != kind::RECTANGLE {
            return None;
        }
        return Some(outlines::rectangle(&clip, size, moment));
    }
    let area = visual.numbers(visual::CLIP_AREA)?;
    Some((area, [[0.0; 2]; 4]))
}

pub(super) fn bitmap_of(resource: &Resource) -> Option<Bitmap> {
    const SURFACE: u32 = 0;
    const IGNORES_ALPHA: u32 = 1;
    let Property::Object(object) = resource.properties.get(&SURFACE)? else {
        return None;
    };
    Some(Bitmap {
        surface: object.downcast()?,
        ignores_alpha: resource.kind == kind::SURFACE_BITMAP
            && resource
                .integer(IGNORES_ALPHA)
                .is_some_and(|flag| flag != 0),
    })
}
