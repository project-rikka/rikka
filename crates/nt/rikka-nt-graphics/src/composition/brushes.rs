use rikka_nt_motion::Way;
use rikka_nt_motion::area::{grown, is_empty, overlap};
use std::sync::Arc;

use super::animation::Moment;
use super::effects::{Ground, flood};
use super::picture::{Contents, Course, Fill, Gradient, Picture, Piece, Source, Spread};
use super::resources::{Node, Resource, kind};
use super::surroundings::{Patch, Surroundings, painted, texels};
use super::transforms::flat_components;
use super::walk::{bitmap_of, content_of_surface, natural_size};

pub(super) fn patches(
    brush: &Resource,
    area: [f32; 4],
    around: &Surroundings,
    moment: &Moment,
) -> Vec<Patch> {
    if is_empty(area) {
        return Vec::new();
    }
    match brush.kind {
        kind::COLOR_BRUSH => vec![Patch::of_color(area, brush.parts(0, [0.0; 4], moment))],
        kind::SURFACE_BRUSH => surface(brush, area, around, moment),
        kind::LINEAR_GRADIENT | kind::RADIAL_GRADIENT => gradient(brush, area, moment)
            .map(|fill| Patch::of_fill(area, fill))
            .into_iter()
            .collect(),
        kind::MASK_BRUSH => masked(brush, area, around, moment),
        kind::NINE_GRID_BRUSH => nine_grid(brush, area, around, moment),
        kind::EFFECT_BRUSH => effect(brush, area, around, moment, &|_| None)
            .into_iter()
            .collect(),
        kind::BACKDROP_BRUSH => {
            let picture = beneath(area, around);
            picture
                .map(|picture| Patch::of_fill(area, Fill::picture(picture, area)))
                .into_iter()
                .collect()
        }
        kind::HOST_BACKDROP_BRUSH => {
            moment.show_below(overlap(around.clip, around.way().apply_to(area)));
            Vec::new()
        }
        kind::WALLPAPER_BRUSH => Vec::new(),
        kind => {
            tracing::debug!(?kind, "brush does not paint");
            Vec::new()
        }
    }
}

pub(super) fn fill(
    brush: &Resource,
    area: [f32; 4],
    around: &Surroundings,
    moment: &Moment,
) -> Fill {
    let mut patches = patches(brush, area, around, moment);
    if patches.len() == 1
        && patches[0].is_nearest.is_none()
        && let Some(fill) = patches.pop().and_then(|patch| patch.into_fill(area))
    {
        return fill;
    }
    let patches = self::patches(brush, area, around, moment);
    flattened(patches, area, around.density())
}

pub(super) fn flattened(patches: Vec<Patch>, area: [f32; 4], density: f32) -> Fill {
    Fill::picture(painted(patches, area, density), area)
}

fn beneath(area: [f32; 4], around: &Surroundings) -> Option<Arc<Picture>> {
    let way = around.way();
    let seen = overlap(way.apply_to(area), around.room);
    if is_empty(seen) {
        return None;
    }
    let edges = [
        seen[0].floor(),
        seen[1].floor(),
        seen[2].ceil(),
        seen[3].ceil(),
    ];
    let extent = [edges[2] - edges[0], edges[3] - edges[1]].map(|len| len as u32);
    let corner = [edges[0] as i32, edges[1] as i32];
    let picture = Picture::new(extent, Contents::Beneath(corner));
    if way.is_upright() && way.apply_to(area) == edges {
        return Some(picture);
    }
    let middle = [(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0];
    let piece = Piece {
        way: way.then(Way::onto(edges)).flattened_at(middle),
        bounds: [0.0, 0.0, 1.0, 1.0],
        is_alone: false,
        is_in_texels: false,
    };
    let fill = Fill {
        source: Source::Picture(picture),
        piece: Some(piece),
    };
    Some(painted(
        vec![Patch::of_fill(area, fill)],
        area,
        around.density(),
    ))
}

fn alignment(brush: &Resource, moment: &Moment) -> [f32; 2] {
    [3, 4].map(|property| brush.number(property, 0.5, moment))
}

fn surface(brush: &Resource, area: [f32; 4], around: &Surroundings, moment: &Moment) -> Vec<Patch> {
    const SURFACE: u32 = 0;
    const STRETCH: u32 = 5;
    const INTERPOLATION: u32 = 6;
    const TRANSFORM: u32 = 7;
    const AS_IT_IS: i64 = 0;
    const FILL: i64 = 1;
    const WHOLE_IN: i64 = 2;
    let Some(surface) = brush.reference(SURFACE) else {
        return Vec::new();
    };
    let surface = surface.read();
    let part = part_of(brush);
    let natural = part.map(|[left, top, right, bottom]| [right - left, bottom - top]);
    let Some(natural) = natural.or_else(|| natural_size(&surface, moment)) else {
        return Vec::new();
    };
    let size = [area[2] - area[0], area[3] - area[1]];
    let ratios = [0, 1].map(|axis| size[axis] / natural[axis]);
    let scale = match brush.integer(STRETCH).unwrap_or(WHOLE_IN) {
        AS_IT_IS => [1.0; 2],
        FILL => ratios,
        WHOLE_IN => [ratios[0].min(ratios[1]); 2],
        _ => [ratios[0].max(ratios[1]); 2],
    };
    let shares = alignment(brush, moment);
    let corner = [0, 1].map(|axis| (size[axis] - natural[axis] * scale[axis]) * shares[axis]);
    let turned = brush.reference(TRANSFORM).map_or(Way::NONE, |transform| {
        Way::flat(flat_components(&transform.read(), size, moment))
    });
    let way = Way::scaled(scale[0], scale[1])
        .then(Way::offset(corner[0], corner[1]))
        .then(turned)
        .then(Way::offset(area[0], area[1]));
    let is_nearest = brush.integer(INTERPOLATION).map(|mode| mode == 0);
    let patches = match part {
        Some(part) => cut_out(&surface, part, around, moment),
        None => {
            let whole = [0.0, 0.0, natural[0], natural[1]];
            content_of_surface(&surface, whole, around, moment)
        }
    };
    patches
        .into_iter()
        .filter_map(|patch| placed(patch, way, area))
        .map(|patch| Patch {
            is_nearest,
            ..patch
        })
        .collect()
}

fn part_of(brush: &Resource) -> Option<[f32; 4]> {
    const PART: u32 = 1;
    let (edges, _) = brush.bytes(PART)?.as_chunks();
    let edges: &[[u8; 4]; 4] = edges.first_chunk()?;
    let part = edges.map(|edge| i32::from_le_bytes(edge) as f32);
    (!is_empty(part)).then_some(part)
}

fn cut_out(
    surface: &Resource,
    part: [f32; 4],
    around: &Surroundings,
    moment: &Moment,
) -> Vec<Patch> {
    let [left, top, right, bottom] = part;
    let area = [0.0, 0.0, right - left, bottom - top];
    let Some(bitmap) = bitmap_of(surface) else {
        return content_of_surface(surface, part, around, moment)
            .into_iter()
            .filter_map(|patch| placed(patch, Way::offset(-left, -top), area))
            .collect();
    };
    let fill = Fill {
        source: Source::Surface(bitmap),
        piece: Some(Piece {
            way: [1.0, 0.0, 0.0, 1.0, left, top],
            bounds: part,
            is_alone: false,
            is_in_texels: true,
        }),
    };
    vec![Patch::of_fill(area, fill)]
}

pub(super) fn placed(patch: Patch, way: Way, area: [f32; 4]) -> Option<Patch> {
    let back = way.inverted()?;
    let seen = overlap(way.apply_to(patch.area), area);
    if is_empty(seen) {
        return None;
    }
    let is_upright = way.is_upright();
    let moved = |fill: Fill| {
        let piece = fill.piece.unwrap_or_else(|| Piece::onto(patch.area));
        Fill {
            piece: Some(Piece {
                way: back.then(Way::flat(piece.way)).flattened_at([0.0; 2]),
                is_alone: piece.is_alone || !is_upright,
                ..piece
            }),
            ..fill
        }
    };
    Some(Patch {
        area: seen,
        paint: patch.paint.map(moved),
        mask: patch.mask.map(moved),
        ..patch
    })
}

fn gradient(brush: &Resource, area: [f32; 4], moment: &Moment) -> Option<Fill> {
    const EXTEND_MODE: u32 = 0;
    const STOPS: u32 = 1;
    const TRANSFORM: u32 = 3;
    const MAPPING: u32 = 4;
    const ABSOLUTE: i64 = 0;
    let mut stops: Vec<(f32, [f32; 4])> = brush
        .references(STOPS)
        .iter()
        .map(|stop| {
            let stop = stop.read();
            (stop.number(0, 0.0, moment), stop.parts(1, [0.0; 4], moment))
        })
        .collect();
    if stops.is_empty() {
        return None;
    }
    stops.sort_by(|(one, _), (other, _)| one.total_cmp(other));
    let point = |property: u32, usual: [f32; 2]| brush.parts(property, usual, moment);
    let course = if brush.kind == kind::LINEAR_GRADIENT {
        Course::Along(point(5, [0.0, 0.0]), point(6, [1.0, 0.0]))
    } else {
        Course::Around {
            center: point(5, [0.5; 2]),
            radius: point(6, [0.5; 2]),
            origin: point(7, [0.0; 2]),
        }
    };
    let size = [area[2] - area[0], area[3] - area[1]];
    let unit = if brush.integer(MAPPING) == Some(ABSOLUTE) {
        [1.0; 2]
    } else {
        size
    };
    let turned = brush.reference(TRANSFORM).map_or(Way::NONE, |transform| {
        Way::flat(flat_components(&transform.read(), size, moment))
    });
    let way = Way::scaled(unit[0], unit[1])
        .then(turned)
        .then(Way::offset(area[0], area[1]));
    Some(Fill {
        source: Source::Gradient(Arc::new(Gradient {
            course,
            spread: match brush.integer(EXTEND_MODE) {
                Some(1) => Spread::Repeat,
                Some(2) => Spread::Mirror,
                _ => Spread::Clamp,
            },
            stops,
        })),
        piece: Some(Piece {
            way: way.inverted()?.flattened_at([0.0; 2]),
            bounds: rikka_nt_motion::area::EVERYWHERE,
            is_alone: false,
            is_in_texels: false,
        }),
    })
}

fn masked(brush: &Resource, area: [f32; 4], around: &Surroundings, moment: &Moment) -> Vec<Patch> {
    const SOURCE: u32 = 0;
    const MASK: u32 = 1;
    let (Some(source), Some(mask)) = (brush.reference(SOURCE), brush.reference(MASK)) else {
        return Vec::new();
    };
    let mask = fill(&mask.read(), area, around, moment);
    let source = source.read();
    let mut patches = patches(&source, area, around, moment);
    if patches.iter().any(|patch| patch.mask.is_some()) {
        patches = vec![Patch::of_fill(area, fill(&source, area, around, moment))];
    }
    for patch in &mut patches {
        patch.mask = Some(mask.clone());
    }
    patches
}

fn nine_grid(
    brush: &Resource,
    area: [f32; 4],
    around: &Surroundings,
    moment: &Moment,
) -> Vec<Patch> {
    const IS_HOLLOW: u32 = 2;
    const SOURCE: u32 = 7;
    const EDGES: [(u32, u32); 4] = [(3, 4), (8, 9), (5, 6), (0, 1)];
    let Some(source) = brush.reference(SOURCE) else {
        return Vec::new();
    };
    let source = source.read();
    let is_hollow = brush.integer(IS_HOLLOW).is_some_and(|hollow| hollow != 0);
    let insets = EDGES.map(|(inset, _)| brush.number(inset, 0.0, moment));
    let shown = EDGES
        .map(|(inset, scale)| brush.number(inset, 0.0, moment) * brush.number(scale, 1.0, moment));
    let natural =
        natural_size_of_brush(&source, moment).unwrap_or([area[2] - area[0], area[3] - area[1]]);
    let whole = [0.0, 0.0, natural[0], natural[1]];
    let source_fill = (source.kind != kind::COLOR_BRUSH).then(|| {
        let patches = patches(&source, whole, around, moment);
        Fill::picture(painted(patches, whole, 1.0), whole)
    });
    let lines = |low: f32, high: f32, before: f32, after: f32| {
        let (first, last) = (low + before, high - after);
        if first <= last {
            [low, first, last, high]
        } else {
            let share = (high - low) / (before + after).max(f32::MIN_POSITIVE);
            [low, low + before * share, low + before * share, high]
        }
    };
    let across = lines(area[0], area[2], shown[0], shown[2]);
    let down = lines(area[1], area[3], shown[1], shown[3]);
    let from_across = lines(0.0, natural[0], insets[0], insets[2]);
    let from_down = lines(0.0, natural[1], insets[1], insets[3]);
    let mut patches = Vec::new();
    for row in 0..3 {
        for column in 0..3 {
            let cell = [across[column], down[row], across[column + 1], down[row + 1]];
            if is_empty(cell) || is_hollow && row == 1 && column == 1 {
                continue;
            }
            let Some(fill) = &source_fill else {
                patches.push(Patch::of_color(cell, source.parts(0, [0.0; 4], moment)));
                continue;
            };
            let from = [
                from_across[column],
                from_down[row],
                from_across[column + 1],
                from_down[row + 1],
            ];
            let bounds = Way::onto(whole).apply_to(from);
            let size = [bounds[2] - bounds[0], bounds[3] - bounds[1]];
            let way = Way::onto(cell)
                .then(Way::scaled(size[0], size[1]))
                .then(Way::offset(bounds[0], bounds[1]));
            let piece = Piece {
                way: way.flattened_at([0.0; 2]),
                bounds,
                is_alone: false,
                is_in_texels: false,
            };
            patches.push(Patch::of_fill(
                cell,
                Fill {
                    source: fill.source.clone(),
                    piece: Some(piece),
                },
            ));
        }
    }
    patches
}

fn natural_size_of_brush(brush: &Resource, moment: &Moment) -> Option<[f32; 2]> {
    match brush.kind {
        kind::SURFACE_BRUSH => part_of(brush)
            .map(|[left, top, right, bottom]| [right - left, bottom - top])
            .or_else(|| natural_size(&brush.reference(0)?.read(), moment)),
        kind::MASK_BRUSH => natural_size_of_brush(&brush.reference(0)?.read(), moment),
        _ => None,
    }
}

pub(super) fn effect(
    brush: &Resource,
    area: [f32; 4],
    around: &Surroundings,
    moment: &Moment,
    layer: &dyn Fn([f32; 4]) -> Option<Arc<Picture>>,
) -> Option<Patch> {
    const TEMPLATE: u32 = 0;
    const NUMBERS: u32 = 1;
    const FIRST_INPUT: u32 = 1 << 31;
    let template = brush.reference(TEMPLATE)?.read();
    let graph = template.effects.as_ref()?;
    let numbers = brush
        .reference(NUMBERS)
        .map(Node::as_ref)
        .map(|set| set.read());
    let numbers = numbers.as_deref();
    let reach = graph.reach(numbers, moment);
    let whole = grown(area, reach.ceil());
    let density = around.density();
    let (extent, _) = texels(whole, density);
    let input = |number: usize| {
        let Some(input) = brush.reference(FIRST_INPUT + number as u32) else {
            return layer(whole).or_else(|| Some(flood([0.0; 4], extent)));
        };
        let input = input.read();
        if input.kind == kind::BACKDROP_BRUSH {
            return beneath(whole, around);
        }
        let patches = patches(&input, area, around, moment);
        Some(painted(patches, whole, density))
    };
    let ground = Ground {
        extent,
        density,
        covered: Way::onto(whole).apply_to(area),
        input: &input,
    };
    let picture = graph.draw(numbers, &ground, moment)?;
    Some(Patch::of_fill(area, Fill::picture(picture, whole)))
}
