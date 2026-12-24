use glam::Vec3;
use modeler_figure::rotation;
use rikka_mesh_bevel::{BevelInput, BevelOptions, bevel};
use rikka_mesh_build::{
    Axis, Falloff, Filling, Growth, Pin, Raise, Smoothing, bridge, deform_rigidly, extrude_faces,
    extrude_rim, falloff_weights, fill, inset_faces, loop_cut, smooth, symmetrize,
};
use rikka_mesh_check::Faults;
use rikka_mesh_edit::{EdgeId, EditMesh, FaceId, SelectMode, VertId};
use rikka_mesh_modifiers::{
    Context, Modifier, ModifierKind, Purpose, Solidify, Subdivision, SubdivisionType, evaluate,
};
use rikka_mesh_reduce::{
    DecimateOptions, JoinTrianglesSettings, RemoveDoublesOptions, decimate,
    dissolve_degenerate_geometry, join_triangles_geometry, remove_doubles, remove_duplicate_faces,
};
use rikka_polymesh::{Polymesh, SHARP_EDGE};
use rikka_rk3d::{Key, Morph, PartRef};
use serde::Deserialize;

use crate::Told;
use crate::bench::{Bench, mark_region, partner_in};
use crate::step::Act;
use crate::value::{Scale, words};
use crate::wheres::{Chosen, Where, nearest_point, nearest_rim};

const SPIKE: f32 = 2.0;
const PAIRED: f32 = 1e-3;

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Fade {
    #[default]
    Smooth,
    Linear,
    Sharp,
    Round,
}

impl From<Fade> for Falloff {
    fn from(fade: Fade) -> Falloff {
        match fade {
            Fade::Smooth => Falloff::Smooth,
            Fade::Linear => Falloff::Linear,
            Fade::Sharp => Falloff::Sharp,
            Fade::Round => Falloff::Round,
        }
    }
}

pub(crate) fn shift(mesh: &mut Polymesh, moves: &[Vec3]) {
    for (position, moved) in mesh.positions.iter_mut().zip(moves) {
        *position += *moved;
    }
    for key in &mut mesh.shape_keys.keys {
        for (position, moved) in key.positions.iter_mut().zip(moves) {
            *position += *moved;
        }
    }
}

/// The mesh with the side of the change copied over the other one.
fn mirrored(place: &PartRef, mesh: &Polymesh, moved: &[Vec3]) -> Told<Vec<Vec3>> {
    let leaning: f32 = mesh
        .positions
        .iter()
        .zip(moved)
        .map(|(at, moved)| at.x * moved.length())
        .sum();
    if leaning == 0.0 {
        return Ok(moved.to_vec());
    }
    let tree = rikka_spatial::PointTree::new(mesh.positions.iter().copied());
    let mut moves = moved.to_vec();
    let mut lost = 0;
    for (point, own) in moves.iter_mut().enumerate() {
        let at = mesh.positions[point];
        if at.x * leaning > 1e-5 * leaning.abs() {
            continue;
        }
        if at.x.abs() <= 1e-5 {
            own.x = 0.0;
            continue;
        }
        let across = Vec3::new(-at.x, at.y, at.z);
        match tree.nearest(across) {
            Some(other) if other.distance < PAIRED => {
                *own = moved[other.index as usize] * Vec3::new(-1.0, 1.0, 1.0);
            }
            _ => lost += 1,
        }
    }
    match lost * 10 > moves.len() {
        true => Err(format!(
            "{place} is not symmetric enough to mirror the change; use mesh.symmetrize first or leave out `mirror`"
        )),
        false => Ok(moves),
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Move {
    part: PartRef,
    #[serde(rename = "where")]
    wanted: Option<Where>,
    by: Option<Vec3>,
    turn: Option<Vec3>,
    scale: Option<Scale>,
    around: Option<Vec3>,
    raise: Option<f32>,
    #[serde(default)]
    radius: f32,
    #[serde(default)]
    falloff: Fade,
    #[serde(default)]
    mirror: bool,
    morph: Option<Key>,
}

impl Move {
    fn moves(&self, mesh: &Polymesh, chosen: &Chosen) -> Told<Vec<Vec3>> {
        if self.by.is_none() && self.turn.is_none() && self.scale.is_none() && self.raise.is_none()
        {
            return Err("give `by`, `turn`, `scale` or `raise`".to_owned());
        }
        let weights = match self.radius > 0.0 {
            true => falloff_weights(mesh, &chosen.points, self.radius, self.falloff.into()),
            false => chosen.weights(),
        };
        let points = chosen.point_list();
        let middle = self.around.unwrap_or_else(|| {
            points
                .iter()
                .map(|&point| mesh.positions[point as usize])
                .sum::<Vec3>()
                / points.len().max(1) as f32
        });
        let by = self.by.unwrap_or_default();
        let turn = rotation(self.turn.unwrap_or_default());
        let factors = self.scale.map_or(Vec3::ONE, Scale::factors);
        let normals = match self.raise {
            Some(_) => mesh.point_normals(),
            None => Vec::new(),
        };
        Ok(mesh
            .positions
            .iter()
            .enumerate()
            .map(|(point, &at)| {
                let weight = weights[point];
                if weight == 0.0 {
                    return Vec3::ZERO;
                }
                let part = glam::Quat::IDENTITY.slerp(turn, weight);
                let scale = Vec3::ONE.lerp(factors, weight);
                let raised = normals.get(point).copied().unwrap_or_default()
                    * self.raise.unwrap_or(0.0)
                    * weight;
                part * ((at - middle) * scale) + middle + by * weight + raised - at
            })
            .collect())
    }
}

impl Act for Move {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let before = bench.poly(&self.part)?;
        let chosen = bench.chosen(&self.part, &before, self.wanted.as_ref())?;
        let mut moves = self.moves(&before, &chosen)?;
        if self.mirror {
            moves = mirrored(&self.part, &before, &moves)?;
        }
        if let Some(key) = &self.morph {
            return self.shape(bench, key, &moves);
        }
        let mut after = before.clone();
        shift(&mut after, &moves);
        bench.put(&self.part, &before, after)
    }
}

impl Move {
    fn shape(&self, bench: &mut Bench, key: &Key, moves: &[Vec3]) -> Told<()> {
        bench.part(&self.part)?;
        let Some(part) = bench.document.part_mut(&self.part) else {
            return Ok(());
        };
        let mesh = part.edited_mesh_mut();
        let ids = mesh.points.to_vec();
        let mut deltas: std::collections::BTreeMap<u32, Vec3> = std::collections::BTreeMap::new();
        if let Some(known) = mesh.morph(key.as_str()) {
            let shape = &known.shape;
            deltas.extend(
                shape
                    .points
                    .iter()
                    .copied()
                    .zip(shape.positions.iter().copied()),
            );
        }
        for (&id, &moved) in ids.iter().zip(moves) {
            if moved.length_squared() > 1e-14 {
                *deltas.entry(id).or_default() += moved;
            }
        }
        let index = mesh.morphs.iter().position(|morph| morph.key == *key);
        let index = index.unwrap_or_else(|| {
            mesh.morphs.push(Morph::new(key.clone(), key.as_str()));
            mesh.morphs.len() - 1
        });
        let shape = &mut mesh.morphs[index].shape;
        shape.normals = Default::default();
        shape.points = deltas.keys().copied().collect();
        shape.positions = deltas.into_values().collect();
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Points {
    part: PartRef,
    points: Vec<(u32, f32, f32, f32)>,
}

impl Act for Points {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let mesh = &bench.part(&self.part)?.mesh;
        let mut moves = vec![Vec3::ZERO; mesh.point_count()];
        for &(id, x, y, z) in &self.points {
            let point = mesh
                .point_index(id)
                .ok_or_else(|| format!("{} has no point {id}", self.part))?;
            moves[point] = Vec3::new(x, y, z) - mesh.positions[point];
        }
        bench.rework(&self.part, None, |mesh, _| {
            shift(mesh, &moves);
            Ok(())
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PinAt {
    at: Vec3,
    to: Vec3,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct PinTo {
    part: PartRef,
    pins: Vec<PinAt>,
    hold: Option<Where>,
    radius: Option<f32>,
}

impl Act for PinTo {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, self.hold.as_ref(), |mesh, held| {
            let mut pins = Vec::new();
            let mut taken = vec![false; mesh.point_count()];
            for pin in &self.pins {
                let point = nearest_point(mesh, pin.at, |_| true).ok_or("the part is empty")?;
                taken[point] = true;
                pins.push(Pin {
                    point: point as u32,
                    target: mesh.positions[point] + (pin.to - pin.at),
                    strength: 1.0,
                });
            }
            let far = |at: Vec3| match self.radius {
                Some(radius) => self.pins.iter().all(|pin| pin.at.distance(at) > radius),
                None => false,
            };
            for (point, taken) in taken.into_iter().enumerate() {
                let is_held = self.hold.is_some() && held.points[point];
                if !taken && (is_held || far(mesh.positions[point])) {
                    pins.push(Pin {
                        point: point as u32,
                        target: mesh.positions[point],
                        strength: 1.0,
                    });
                }
            }
            deform_rigidly(mesh, &pins).map_err(words)
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Smooth {
    part: PartRef,
    #[serde(rename = "where")]
    wanted: Option<Where>,
    #[serde(default = "half")]
    strength: f32,
    #[serde(default = "few")]
    times: u32,
    #[serde(default)]
    along_surface: bool,
}

fn half() -> f32 {
    0.5
}

fn few() -> u32 {
    5
}

impl Act for Smooth {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, self.wanted.as_ref(), |mesh, chosen| {
            let smoothing = Smoothing {
                iterations: self.times.min(200),
                strength: self.strength.clamp(0.0, 1.0),
                along_surface: self.along_surface,
            };
            smooth(mesh, &chosen.weights(), smoothing);
            Ok(())
        })
    }
}

fn faces_of(chosen: &Chosen) -> Told<Vec<u32>> {
    let faces = chosen.face_list();
    match faces.is_empty() {
        true => Err("`where` holds no whole face".to_owned()),
        false => Ok(faces),
    }
}

fn growth(
    by: Option<Vec3>,
    height: Option<f32>,
    steps: Option<u32>,
    scale: Option<f32>,
    turn: Option<Vec3>,
) -> Told<Growth> {
    let raise = match (by, height) {
        (Some(by), None) => Raise::Along(by),
        (None, Some(height)) => Raise::Normals(height),
        _ => return Err("give either `by` or `height`".to_owned()),
    };
    Ok(Growth {
        steps: steps.unwrap_or(1).clamp(1, 64),
        scale: scale.unwrap_or(1.0),
        turn: rotation(turn.unwrap_or_default()),
        ..Growth::new(raise)
    })
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Extrude {
    part: PartRef,
    #[serde(rename = "where")]
    wanted: Where,
    by: Option<Vec3>,
    height: Option<f32>,
    steps: Option<u32>,
    scale: Option<f32>,
    turn: Option<Vec3>,
    #[serde(default)]
    each: bool,
}

impl Act for Extrude {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let growth = Growth {
            individual: self.each,
            ..growth(self.by, self.height, self.steps, self.scale, self.turn)?
        };
        bench.rework(&self.part, Some(&self.wanted), |mesh, chosen| {
            *mesh = extrude_faces(mesh, &faces_of(chosen)?, &growth)
                .map_err(words)?
                .mesh;
            Ok(())
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Inset {
    part: PartRef,
    #[serde(rename = "where")]
    wanted: Where,
    width: f32,
    #[serde(default)]
    depth: f32,
    #[serde(default)]
    each: bool,
}

impl Act for Inset {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, Some(&self.wanted), |mesh, chosen| {
            let faces = faces_of(chosen)?;
            *mesh = inset_faces(mesh, &faces, self.width, self.depth, self.each)
                .map_err(words)?
                .mesh;
            Ok(())
        })
    }
}

fn no_rim(place: &PartRef) -> String {
    format!("{place} is closed; it has no rim")
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Rim {
    part: PartRef,
    at: Vec3,
    by: Option<Vec3>,
    height: Option<f32>,
    steps: Option<u32>,
    scale: Option<f32>,
    turn: Option<Vec3>,
    region: Option<Key>,
}

impl Act for Rim {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let growth = growth(self.by, self.height, self.steps, self.scale, self.turn)?;
        bench.rework(&self.part, None, |mesh, _| {
            let rim = nearest_rim(mesh, self.at).ok_or_else(|| no_rim(&self.part))?;
            let grown = extrude_rim(mesh, &rim, &growth).map_err(words)?;
            *mesh = grown.mesh;
            if let Some(region) = &self.region {
                mark_region(mesh, region, |face| grown.added.contains(&(face as u32)));
            }
            Ok(())
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum How {
    Grid,
    #[default]
    Fan,
    Polygon,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Fill {
    part: PartRef,
    at: Vec3,
    #[serde(default)]
    how: How,
}

impl Act for Fill {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let filling = match self.how {
            How::Grid => Filling::Grid,
            How::Fan => Filling::Fan,
            How::Polygon => Filling::Polygon,
        };
        bench.rework(&self.part, None, |mesh, _| {
            let rim = nearest_rim(mesh, self.at).ok_or_else(|| no_rim(&self.part))?;
            *mesh = fill(mesh, &rim, filling).map_err(words)?.mesh;
            Ok(())
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Bridge {
    part: PartRef,
    from: Vec3,
    to: Vec3,
    #[serde(default = "one")]
    segments: u32,
}

fn one() -> u32 {
    1
}

impl Act for Bridge {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, None, |mesh, _| {
            let rim = |at: Vec3| nearest_rim(mesh, at).ok_or_else(|| no_rim(&self.part));
            let (first, second) = (rim(self.from)?, rim(self.to)?);
            if first == second {
                return Err("`from` and `to` lie at the same rim".to_owned());
            }
            *mesh = bridge(mesh, &first, &second, self.segments.clamp(1, 64))
                .map_err(words)?
                .mesh;
            Ok(())
        })
    }
}

pub(crate) fn nearest_edge(mesh: &Polymesh, at: Vec3, along: Option<Vec3>) -> Option<usize> {
    let along = along.and_then(Vec3::try_normalize);
    (0..mesh.edge_count())
        .filter_map(|edge| {
            let [a, b] = mesh.edges[edge].map(|point| mesh.positions[point as usize]);
            let distance = rikka_spatial::closest_point_on_segment(at, a, b)
                .point
                .distance(at);
            let straight = match along {
                Some(along) => (b - a).normalize_or_zero().dot(along).abs(),
                None => 1.0,
            };
            (straight > 0.7).then_some((edge, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(edge, _)| edge)
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Cut {
    part: PartRef,
    at: Vec3,
    along: Vec3,
    #[serde(default = "one")]
    count: u32,
    share: Option<f32>,
}

impl Act for Cut {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, None, |mesh, _| {
            let edge = nearest_edge(mesh, self.at, Some(self.along))
                .ok_or("no edge runs that way near `at`")?;
            let shares: Vec<f32> = match self.share {
                Some(share) => vec![share.clamp(0.01, 0.99)],
                None => (1..=self.count.clamp(1, 64))
                    .map(|cut| cut as f32 / (self.count.clamp(1, 64) + 1) as f32)
                    .collect(),
            };
            *mesh = loop_cut(mesh, edge, &shares).map_err(words)?.mesh;
            Ok(())
        })
    }
}

pub(crate) fn beveled(
    mesh: &Polymesh,
    is_wanted: impl Fn([u32; 2]) -> bool,
    width: f32,
    segments: u32,
) -> Told<Polymesh> {
    let mut edit = EditMesh::from_polymesh(mesh).map_err(words)?;
    let verts: Vec<VertId> = edit.verts().collect();
    let edges: Vec<EdgeId> = edit.edges().collect();
    let mut input = BevelInput::default();
    for (edge, points) in edges.into_iter().zip(&mesh.edges) {
        if is_wanted(*points) {
            input.edges.insert(edge);
            points.iter().for_each(|&point| {
                input.verts.insert(verts[point as usize]);
            });
        }
    }
    if input.edges.is_empty() {
        return Err("no edge is meant".to_owned());
    }
    let options = BevelOptions {
        width,
        segments: segments.clamp(1, 32),
        clamp_overlap: true,
        ..BevelOptions::default()
    };
    bevel(&mut edit, &input, &options).map_err(words)?;
    Ok(edit.to_polymesh())
}

fn edge_angles(mesh: &Polymesh) -> Vec<f32> {
    let normals = mesh.face_normals();
    let faces = mesh.edge_faces();
    (0..mesh.edge_count())
        .map(|edge| match faces.get(edge) {
            [a, b] => normals[*a as usize]
                .angle_between(normals[*b as usize])
                .to_degrees(),
            _ => 0.0,
        })
        .collect()
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Bevel {
    part: PartRef,
    #[serde(rename = "where")]
    wanted: Option<Where>,
    width: f32,
    segments: Option<u32>,
    angle: Option<f32>,
}

impl Act for Bevel {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, self.wanted.as_ref(), |mesh, chosen| {
            let least = self.angle.unwrap_or(30.0);
            let angles = edge_angles(mesh);
            let sharp: std::collections::BTreeSet<[u32; 2]> = mesh
                .edges
                .iter()
                .zip(angles)
                .filter(|(_, angle)| *angle >= least)
                .map(|(edge, _)| *edge)
                .collect();
            let is_wanted = |edge: [u32; 2]| {
                sharp.contains(&edge) && edge.iter().all(|&point| chosen.points[point as usize])
            };
            *mesh = beveled(mesh, is_wanted, self.width, self.segments.unwrap_or(2))?;
            Ok(())
        })
    }
}

struct Alone;

impl Context for Alone {
    fn object_matrix(&self) -> glam::Mat4 {
        glam::Mat4::IDENTITY
    }

    fn material_count(&self) -> usize {
        usize::from(u16::MAX)
    }
}

fn modified(mesh: &Polymesh, kind: impl Into<ModifierKind>) -> Polymesh {
    let stack = [Modifier::new("Step", kind)];
    evaluate(mesh, &stack, &Alone, Purpose::Render).mesh
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Subdivide {
    part: PartRef,
    #[serde(default = "one")]
    levels: u32,
    #[serde(default)]
    simple: bool,
}

const MOST_FACES: usize = 2_000_000;

impl Act for Subdivide {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let levels = self.levels.clamp(1, 4) as u8;
        bench.rework(&self.part, None, |mesh, _| {
            if mesh.corner_count() << (2 * (levels - 1)) > MOST_FACES {
                return Err("that would make more than two million faces".to_owned());
            }
            let kind = Subdivision {
                levels,
                render_levels: levels,
                subdivision_type: match self.simple {
                    true => SubdivisionType::Simple,
                    false => SubdivisionType::CatmullClark,
                },
                ..Subdivision::default()
            };
            *mesh = modified(mesh, kind);
            Ok(())
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Thicken {
    part: PartRef,
    thickness: f32,
    #[serde(default)]
    outwards: bool,
    inside: Option<Key>,
}

impl Act for Thicken {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, None, |mesh, _| {
            let faces = mesh.face_count();
            let kind = Solidify {
                thickness: self.thickness,
                offset: if self.outwards { 1.0 } else { -1.0 },
                use_even_offset: true,
                ..Solidify::default()
            };
            let middle = mesh.positions.clone();
            *mesh = modified(mesh, kind);
            let farthest = self.thickness.abs() * SPIKE;
            for (point, position) in mesh.positions.iter_mut().enumerate() {
                let start = middle[point % middle.len()];
                *position = start + (*position - start).clamp_length_max(farthest);
            }
            if let Some(region) = &self.inside {
                mark_region(mesh, region, |face| (faces..faces * 2).contains(&face));
            }
            Ok(())
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Delete {
    part: PartRef,
    #[serde(rename = "where")]
    wanted: Where,
}

impl Act for Delete {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, Some(&self.wanted), |mesh, chosen| {
            let faces = faces_of(chosen)?;
            if faces.len() == mesh.face_count() {
                return Err("that is every face; use part.remove".to_owned());
            }
            let keep: Vec<bool> = chosen.faces.iter().map(|chosen| !chosen).collect();
            mesh.retain_faces(&keep);
            mesh.remove_loose();
            Ok(())
        })
    }
}

fn selected(mesh: &Polymesh, points: &[bool]) -> Told<EditMesh> {
    let mut edit = EditMesh::from_polymesh(mesh).map_err(words)?;
    edit.set_select_mode(SelectMode::VERT);
    let verts: Vec<VertId> = edit.verts().collect();
    for (vert, chosen) in verts.into_iter().zip(points) {
        edit.select_vert(vert, *chosen);
    }
    Ok(edit)
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Merge {
    part: PartRef,
    #[serde(rename = "where")]
    wanted: Option<Where>,
    distance: f32,
}

fn merged(mesh: &Polymesh, points: &[bool], distance: f32) -> Told<Polymesh> {
    let mut edit = selected(mesh, points)?;
    let options = RemoveDoublesOptions {
        threshold: distance,
        ..RemoveDoublesOptions::default()
    };
    remove_doubles(&mut edit, &options).map_err(words)?;
    Ok(edit.to_polymesh())
}

impl Act for Merge {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, self.wanted.as_ref(), |mesh, chosen| {
            *mesh = merged(mesh, &chosen.points, self.distance)?;
            Ok(())
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Simplify {
    part: PartRef,
    triangles: Option<usize>,
    ratio: Option<f32>,
}

impl Act for Simplify {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, None, |mesh, chosen| {
            let count = mesh.corner_count() - 2 * mesh.face_count();
            let ratio = match (self.triangles, self.ratio) {
                (Some(wanted), None) => wanted as f32 / count.max(1) as f32,
                (None, Some(ratio)) => ratio,
                _ => return Err("give either `triangles` or `ratio`".to_owned()),
            };
            if ratio >= 1.0 {
                return Err(format!("it has {count} triangles already"));
            }
            let mut edit = selected(mesh, &chosen.points)?;
            let options = DecimateOptions {
                ratio: ratio.max(0.001),
                ..DecimateOptions::default()
            };
            decimate(&mut edit, &options).map_err(words)?;
            *mesh = edit.to_polymesh();
            Ok(())
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Quads {
    part: PartRef,
    #[serde(rename = "where")]
    wanted: Option<Where>,
}

impl Act for Quads {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, self.wanted.as_ref(), |mesh, chosen| {
            let mut edit = EditMesh::from_polymesh(mesh).map_err(words)?;
            let faces: Vec<FaceId> = edit
                .faces()
                .zip(&chosen.faces)
                .filter(|(_, chosen)| **chosen)
                .map(|(face, _)| face)
                .collect();
            let settings = JoinTrianglesSettings {
                face_threshold: 40f32.to_radians(),
                shape_threshold: 40f32.to_radians(),
                topology_influence: 1.0,
                uvs: true,
                vcols: false,
                seam: true,
                sharp: true,
                materials: true,
                deselect_joined: false,
            };
            join_triangles_geometry(&mut edit, &faces, &settings);
            *mesh = edit.to_polymesh();
            Ok(())
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Keep {
    Left,
    Right,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Symmetrize {
    part: PartRef,
    keep: Keep,
}

/// Names the joint on the other side of the figure.
pub(crate) fn partner_of(
    bench: &Bench,
    place: &PartRef,
) -> impl Fn(&str) -> Option<String> + use<> {
    let partner = partner_in(&bench.document);
    let place = place.clone();
    move |name: &str| partner(&place, name)
}

impl Act for Symmetrize {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let partner = partner_of(bench, &self.part);
        bench.rework(&self.part, None, |mesh, _| {
            let keeps_left = matches!(self.keep, Keep::Left);
            *mesh = symmetrize(mesh, Axis::X, keeps_left, 1e-4, &partner).map_err(words)?;
            Ok(())
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Repair {
    part: PartRef,
    #[serde(rename = "where")]
    flip: Option<Where>,
}

/// Turns faces to look outwards. Open pieces have no inside, so they look away from the middle.
fn oriented(mesh: &mut Polymesh) {
    let orientation = mesh.orientation();
    let pieces = &orientation.components.ids;
    let middle = mesh.positions.iter().sum::<Vec3>() / mesh.point_count().max(1) as f32;
    let mut outwards = vec![0.0f32; orientation.closed.len()];
    for face in 0..mesh.face_count() {
        let points: Vec<Vec3> = mesh
            .face_verts(face)
            .iter()
            .map(|&point| mesh.positions[point as usize])
            .collect();
        let area: Vec3 = points[1..]
            .windows(2)
            .map(|pair| (pair[0] - points[0]).cross(pair[1] - points[0]))
            .sum();
        let away = (points[0] - middle).dot(area);
        outwards[pieces[face] as usize] += if orientation.flipped[face] {
            -away
        } else {
            away
        };
    }
    let wrong: Vec<bool> = (0..mesh.face_count())
        .map(|face| {
            let piece = pieces[face] as usize;
            let looks_in = !orientation.closed[piece] && outwards[piece] < 0.0;
            orientation.flipped[face] != looks_in
        })
        .collect();
    flip(mesh, &wrong);
}

fn flip(mesh: &mut Polymesh, wrong: &[bool]) {
    if !wrong.contains(&true) {
        return;
    }
    let faces: Vec<(u32, Vec<u32>)> = (0..mesh.face_count())
        .map(|face| {
            let mut corners: Vec<u32> = mesh.face(face).map(|corner| corner as u32).collect();
            if wrong[face] {
                corners[1..].reverse();
            }
            (face as u32, corners)
        })
        .collect();
    mesh.rebuild_faces(
        faces
            .iter()
            .map(|(face, corners)| (*face, corners.as_slice())),
    );
    mesh.ensure_edges();
}

impl Act for Repair {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let before = Faults::of(&bench.poly(&self.part)?);
        bench.rework(&self.part, self.flip.as_ref(), |mesh, chosen| {
            if self.flip.is_some() {
                flip(mesh, &chosen.faces);
                return Ok(());
            }
            let mut edit = EditMesh::from_polymesh(mesh).map_err(words)?;
            let edges: Vec<EdgeId> = edit.edges().collect();
            dissolve_degenerate_geometry(&mut edit, &edges, 1e-6);
            let faces: Vec<FaceId> = edit.faces().collect();
            remove_duplicate_faces(&mut edit, &faces);
            *mesh = edit.to_polymesh();
            mesh.remove_loose();
            mesh.ensure_edges();
            oriented(mesh);
            Ok(())
        })?;
        let after = Faults::of(&bench.poly(&self.part)?);
        let count = |faults: &Faults| {
            faults.crowded_edges.len()
                + faults.twisted_edges.len()
                + faults.inverted_faces.len()
                + faults.flat_faces.len()
                + faults.doubled_faces.len()
                + faults.pinched_points.len()
                + faults.loose_points.len()
                + faults.loose_edges.len()
        };
        if self.flip.is_none() {
            bench.note(format!(
                "{} had {} faults, now {}",
                self.part,
                count(&before),
                count(&after)
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Shade {
    part: PartRef,
    angle: f32,
}

impl Act for Shade {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.rework(&self.part, None, |mesh, _| {
            mesh.remove_attribute(rikka_polymesh::CUSTOM_NORMAL);
            mesh.remove_attribute(SHARP_EDGE);
            mesh.set_smooth(true, false);
            mesh.sharpen_by_angle(self.angle.to_radians(), false);
            Ok(())
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Region {
    part: PartRef,
    region: Key,
    #[serde(rename = "where")]
    wanted: Option<Where>,
    name: Option<String>,
}

impl Act for Region {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let faces = match &self.wanted {
            Some(wanted) => {
                let mesh = bench.poly(&self.part)?;
                let chosen = bench.chosen(&self.part, &mesh, Some(wanted))?;
                let ids = &bench.part(&self.part)?.edited_mesh().faces;
                Some(
                    faces_of(&chosen)?
                        .into_iter()
                        .map(|face| ids[face as usize])
                        .collect(),
                )
            }
            None => None,
        };
        bench.part(&self.part)?;
        let Some(part) = bench.document.part_mut(&self.part) else {
            return Ok(());
        };
        let regions = &mut part.edited_mesh_mut().regions;
        match faces {
            Some(faces) => {
                let known = regions.get(&self.region).map(|region| region.name.clone());
                let name = self.name.clone().or(known);
                regions.insert(
                    self.region.clone(),
                    rikka_rk3d::Region {
                        name: name.unwrap_or_else(|| self.region.to_string()),
                        faces,
                    },
                );
            }
            None => {
                regions
                    .remove(&self.region)
                    .ok_or_else(|| format!("{} has no region {}", self.part, self.region))?;
                bench.document.drop_broken_references();
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Assign {
    part: PartRef,
    material: String,
    #[serde(rename = "where")]
    wanted: Option<Where>,
}

impl Act for Assign {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let material = bench.material(&self.part.owner, &self.material)?;
        let slot = bench.slot(&self.part, &material)?;
        bench.rework(&self.part, self.wanted.as_ref(), |mesh, chosen| {
            for face in faces_of(chosen)? {
                mesh.material_indices_mut()[face as usize] = slot;
            }
            Ok(())
        })?;
        drop_unused_slots(bench, &self.part)
    }
}

/// Takes slots away that no face shows any more.
pub(crate) fn drop_unused_slots(bench: &mut Bench, place: &PartRef) -> Told<()> {
    let before = bench.poly(place)?;
    let count = bench.part(place)?.definition.materials.len();
    let mut used = vec![false; count];
    for face in 0..before.face_count() {
        if let Some(used) = used.get_mut(before.material_index(face).max(0) as usize) {
            *used = true;
        }
    }
    if !used.contains(&false) || !used.contains(&true) {
        return Ok(());
    }
    let mut kept = 0;
    let renumbered: Vec<i32> = used
        .iter()
        .map(|used| {
            kept += i32::from(*used);
            kept - 1
        })
        .collect();
    let mut after = before.clone();
    for slot in after.material_indices_mut() {
        *slot = renumbered[(*slot).max(0) as usize];
    }
    let mut flags = used.into_iter();
    bench
        .definition(place)?
        .materials
        .retain(|_| flags.next().unwrap_or(true));
    bench.put(place, &before, after)?;
    bench.document.drop_broken_references();
    Ok(())
}
