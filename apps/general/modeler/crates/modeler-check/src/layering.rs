use glam::Vec3;
use modeler_figure::{Surface, swinging, worn};
use rikka_mesh_check::{Shell, pressed, sunken};
use rikka_model_core::PartSlot;
use rikka_rk3d::{Document, Key, Overlap, Relation, Result, Selected, Selection};

use crate::PARALLEL;
use crate::finding::{Finding, Kind};

const REACH: f32 = 0.05;
const GRAZED: f32 = 0.01;
const FEW: usize = 8;
const NOTICED: f32 = 0.0005;
const MOST_PULL: f32 = 3.0;
const SHORTEST: f32 = 0.004;

/// Where one layer dips into the one below.
struct Sinking {
    depth: f32,
    points: usize,
    at: Vec3,
}

/// A worn surface, ready to be compared with others.
pub(crate) struct Layer {
    surface: Surface,
    shell: Option<Shell>,
    shown: Vec<bool>,
}

/// Every surface an outfit shows.
pub(crate) fn layers(document: &Document, outfit: Option<&Key>) -> Result<Vec<Layer>> {
    let surfaces = worn(document, outfit)?;
    let shells = PARALLEL.map(&surfaces, |surface| {
        Shell::new(&surface.positions, &surface.triangles)
    });
    let layers = surfaces.into_iter().zip(shells);
    Ok(layers
        .map(|(surface, shell)| Layer {
            shown: surface.shown_points(),
            surface,
            shell,
        })
        .collect())
}

fn names(selection: &Selection, surface: &Surface, home: &Surface) -> bool {
    match &selection.selected {
        Selected::Local => surface.place == home.place,
        Selected::Part(part) => *part == surface.place,
        Selected::Slot(slot) => *slot == surface.slot,
    }
}

/// How deep the two may cut into each other, or nothing when it does not matter.
fn allowed<'a>(
    mut overlaps: impl Iterator<Item = &'a Overlap>,
    outer: &Surface,
    inner: &Surface,
) -> Option<f32> {
    let about = overlaps.find(|overlap| {
        (names(&overlap.region, outer, outer) && names(&overlap.against, inner, outer))
            || (names(&overlap.region, inner, outer) && names(&overlap.against, outer, outer))
    });
    match about.map(|overlap| (overlap.relation, overlap.max_depth)) {
        Some((Relation::Ignore, _) | (Relation::Through, None)) => None,
        Some((Relation::Through | Relation::Touch, Some(depth))) => Some(depth),
        Some((Relation::Touch, None)) => Some(0.004),
        _ => Some(NOTICED),
    }
}

fn is_expected(outer: &Surface, inner: &Surface) -> bool {
    let is_head = |slot: PartSlot| matches!(slot, PartSlot::Face | PartSlot::Hair);
    let body = |slot: PartSlot| slot == PartSlot::Body || is_head(slot);
    (is_head(outer.slot) && body(inner.slot)) || (body(outer.slot) && body(inner.slot))
}

fn sinking(
    [outer_rest, inner_rest]: [&Layer; 2],
    [outer, inner]: [&Layer; 2],
    moves: &[bool],
    depth: f32,
) -> Option<Sinking> {
    let (inner_shell, outer_shell) = (inner.shell.as_ref()?, outer.shell.as_ref()?);
    let rest_shell = inner_rest.shell.as_ref()?;
    let mut pressed = pressed(rest_shell, inner_shell, &outer_rest.surface.positions);
    for (pressed, moves) in pressed.iter_mut().zip(moves) {
        *pressed |= moves;
    }
    let contact = sunken(
        inner_shell,
        outer_shell,
        -depth,
        REACH,
        &|point| outer.shown[point as usize] && !pressed[point as usize],
        &|point| inner.shown[point as usize],
    );
    let below = contact
        .sunken
        .iter()
        .map(|sunken| (sunken.depth, outer.surface.positions[sunken.point as usize]));
    let through = contact
        .pokes
        .iter()
        .filter(|poke| poke.depth > 0.0)
        .map(|poke| (poke.depth, inner.surface.positions[poke.point as usize]));
    let all: Vec<(f32, Vec3)> = below.chain(through).collect();
    let (worst, at) = all.iter().copied().max_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(Sinking {
        depth: worst + depth,
        points: all.len(),
        at,
    })
}

fn tears(rest: &Document, surface: &Surface) -> Option<Finding> {
    let mesh = &rest.part(&surface.place)?.mesh;
    let mut worst = (1.0f32, Vec3::ZERO);
    let mut count = 0;
    for triangle in &surface.triangles {
        for at in 0..3 {
            let (a, b) = (triangle[at] as usize, triangle[(at + 1) % 3] as usize);
            let before = mesh.positions[a].distance(mesh.positions[b]);
            if before < SHORTEST {
                continue;
            }
            let pull = surface.positions[a].distance(surface.positions[b]) / before;
            count += usize::from(pull > MOST_PULL);
            if pull > worst.0 {
                worst = (pull, surface.positions[a]);
            }
        }
    }
    (count > 0).then(|| Finding {
        at: Some(worst.1),
        amount: worst.0,
        ..Finding::new(
            Kind::Tears,
            &surface.place.to_string(),
            format!(
                "{count} edges stretch up to {:.1}×; smooth the weights there",
                worst.0
            ),
        )
    })
}

/// What is wrong between the layers of an outfit in one pose. `general` are the overlaps the
/// outfit itself expects.
pub(crate) fn contacts(
    document: &Document,
    resting: &[Layer],
    layers: &[Layer],
    general: &[Overlap],
    pose: Option<&Key>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (outer_layer, outer_rest) in layers.iter().zip(resting) {
        let outer = &outer_layer.surface;
        let part = document.part(&outer.place);
        let own = part.map_or(&[][..], |part| &part.definition.overlaps);
        let moves = match (pose, part) {
            (Some(_), Some(part)) => swinging(&outer.place, part),
            _ => Vec::new(),
        };
        for (inner_layer, inner_rest) in layers.iter().zip(resting) {
            let inner = &inner_layer.surface;
            if inner.layer >= outer.layer || is_expected(outer, inner) {
                continue;
            }
            let Some(depth) = allowed(own.iter().chain(general), outer, inner) else {
                continue;
            };
            let sinking = sinking(
                [outer_rest, inner_rest],
                [outer_layer, inner_layer],
                &moves,
                depth,
            );
            if let Some(sinking) = sinking {
                let is_slight = sinking.points <= FEW && sinking.depth <= GRAZED;
                let kind = match pose.is_some() && is_slight {
                    true => Kind::Grazes,
                    false => Kind::Sinks,
                };
                findings.push(Finding {
                    at: Some(sinking.at),
                    amount: sinking.depth * 1000.0,
                    against: Some(inner.place.to_string()),
                    ..Finding::new(
                        kind,
                        &outer.place.to_string(),
                        format!(
                            "{:.1} mm into {} at {} points",
                            sinking.depth * 1000.0,
                            inner.place,
                            sinking.points
                        ),
                    )
                });
            }
        }
        findings.extend(tears(document, outer));
    }
    let name = pose.map_or("rest", Key::as_str);
    for finding in &mut findings {
        finding.poses.push(name.to_owned());
    }
    findings
}
