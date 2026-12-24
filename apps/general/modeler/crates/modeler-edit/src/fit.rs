use std::collections::{BTreeMap, BTreeSet};

use glam::{Affine3A, Mat3, Vec3};
use modeler_figure::{Stance, Surface, swinging, worn};
use rikka_mesh_build::{Smoothing, smooth};
use rikka_mesh_check::{Contact, Faults, Shell, lifted, pressed, sunken};
use rikka_polymesh::{GroupedIndices, Polymesh};
use rikka_rk3d::{Key, PartRef, Pose, REGION_PREFIX, Region, Scope, Selected, Selection};
use rikka_rk3d_build::{StackCache, build};
use rikka_spatial::{Culling, Ray, TriangleBvh};
use serde::Deserialize;

use crate::Told;
use crate::bench::{Attach, Bench, listed, partner_in};
use crate::combine::taken_from;
use crate::joined::Joined;
use crate::mesh::shift;
use crate::step::Act;
use crate::value::words;
use crate::wheres::Where;

const GAP: f32 = 0.002;
const REACH: f32 = 0.05;
const ROUNDS: usize = 16;
const STUCK: f32 = 0.6;

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Cover {
    part: PartRef,
    from: PartRef,
    #[serde(rename = "where")]
    wanted: Option<Where>,
    #[serde(default = "loose")]
    gap: f32,
    #[serde(default)]
    even: u32,
    #[serde(flatten)]
    attach: Attach,
}

fn loose() -> f32 {
    0.004
}

impl Act for Cover {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let source = bench.shown(&self.from)?;
        let chosen = bench.chosen(&self.from, &source, self.wanted.as_ref())?;
        let faces = chosen.face_list();
        if faces.is_empty() {
            return Err("`where` holds no whole face".to_owned());
        }
        let normals = source.point_normals();
        let mut lifted = taken_from(bench, &self.from, &self.part)?;
        lifted.shape_keys = Default::default();
        lifted
            .attributes
            .retain(|attribute| !attribute.name.starts_with(REGION_PREFIX));
        lifted.remove_attribute(rikka_polymesh::CUSTOM_NORMAL);
        for (position, normal) in lifted.positions.iter_mut().zip(&normals) {
            *position += *normal * self.gap;
        }
        let mut made = lifted.extract(&faces);
        if self.even > 0 {
            let all = vec![1.0; made.point_count()];
            let smoothing = Smoothing {
                iterations: self.even.min(100),
                strength: 0.5,
                along_surface: false,
            };
            smooth(&mut made, &all, smoothing);
            let triangles = source.triangulate().points(&source);
            if let Some(below) = Shell::new(&source.positions, &triangles) {
                for position in &mut made.positions {
                    if let Some(touch) = below.touch(*position, REACH)
                        && touch.height < self.gap
                    {
                        *position += touch.normal * (self.gap - touch.height);
                    }
                }
            }
        }
        bench.add(&self.part, made, &self.attach)
    }
}

/// The surfaces that lie below a part where it is worn.
fn below(bench: &Bench, place: &PartRef, asked: Option<&[PartRef]>) -> Told<Vec<Surface>> {
    let own = bench.part(place)?.definition.layer;
    let outfit = place.owner.outfit();
    let surfaces = worn(&bench.document, outfit).map_err(words)?;
    let known = listed(surfaces.iter().map(|surface| &surface.place));
    let found: Vec<Surface> = surfaces
        .into_iter()
        .filter(|surface| surface.place != *place)
        .filter(|surface| match asked {
            Some(asked) => asked.contains(&surface.place),
            None => surface.layer < own,
        })
        .collect();
    match found.is_empty() {
        true => Err(format!(
            "nothing worn lies below {place}; worn are {known}. Give `from`, or set the layers"
        )),
        false => Ok(found),
    }
}

fn rest() -> Pose {
    Pose {
        name: "Rest".to_owned(),
        role: None,
        check: true,
        bones: BTreeMap::new(),
        shapes: BTreeMap::new(),
        expressions: BTreeMap::new(),
    }
}

/// The rest pose, then the asked poses, or every check pose.
fn poses(bench: &Bench, asked: Option<&BTreeSet<Key>>) -> Told<Vec<(String, Pose)>> {
    let known = &bench.document.poses;
    if let Some(missing) = asked
        .into_iter()
        .flatten()
        .find(|key| !known.contains_key(*key))
    {
        return Err(format!(
            "there is no pose \"{missing}\"; the poses are {}",
            listed(known.keys())
        ));
    }
    let chosen = known.iter().filter(|(key, pose)| match asked {
        Some(asked) => asked.contains(*key),
        None => pose.check,
    });
    Ok(std::iter::once(("rest".to_owned(), rest()))
        .chain(chosen.map(|(key, pose)| (key.to_string(), pose.clone())))
        .collect())
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Clear {
    part: PartRef,
    from: Option<Vec<PartRef>>,
    #[serde(default = "gap")]
    gap: f32,
    #[serde(default = "reach")]
    reach: f32,
    poses: Option<BTreeSet<Key>>,
    hold: Option<Where>,
}

fn gap() -> f32 {
    GAP
}

fn reach() -> f32 {
    REACH
}

/// The connected piece every point belongs to.
fn pieces(mesh: &Polymesh) -> Vec<u32> {
    let components = mesh.face_components();
    let mut pieces = vec![u32::MAX; mesh.point_count()];
    for (face, &piece) in components.ids.iter().enumerate() {
        for &point in mesh.face_verts(face) {
            pieces[point as usize] = piece;
        }
    }
    pieces
}

/// The points of faces that cut through each other, and those around them.
fn crossed_points(mesh: &Polymesh, around: &GroupedIndices) -> Vec<bool> {
    let mut crossed = vec![false; mesh.point_count()];
    for face in Faults::default()
        .with_crossings(mesh)
        .crossings
        .iter()
        .flatten()
    {
        for &point in mesh.face_verts(*face as usize) {
            crossed[point as usize] = true;
            for &other in around.get(point as usize) {
                crossed[other as usize] = true;
            }
        }
    }
    crossed
}

/// One pose, with what lies below in it.
struct Standing {
    name: String,
    inner: Shell,
    skins: Vec<Affine3A>,
    /// The points that do not count here.
    left_out: Vec<bool>,
}

fn skinned(positions: &[Vec3], skins: &[Affine3A]) -> Vec<Vec3> {
    positions
        .iter()
        .zip(skins)
        .map(|(position, skin)| skin.transform_point3(*position))
        .collect()
}

/// Where a layer sinks in one pose.
struct Sunk {
    standing: usize,
    outer: Shell,
    contact: Contact,
}

/// Places for the points of a layer, and where they still sink.
struct Attempt {
    positions: Vec<Vec3>,
    sunk: Vec<Sunk>,
}

impl Attempt {
    fn depth(&self) -> f32 {
        self.sunk.iter().map(|sunk| sunk.contact.depth()).sum()
    }
}

/// A layer that is moved until it is free of what lies below in every pose.
struct Clearing {
    start: Polymesh,
    shell: Shell,
    standings: Vec<Standing>,
    held: Vec<bool>,
    around: GroupedIndices,
    pieces: Vec<u32>,
    gap: f32,
    reach: f32,
}

impl Clearing {
    fn attempt(&self, positions: Vec<Vec3>) -> Attempt {
        let standings = self.standings.iter().enumerate();
        let sunk = standings.filter_map(|(index, standing)| {
            let outer = self.shell.moved(skinned(&positions, &standing.skins))?;
            let contact = sunken(
                &standing.inner,
                &outer,
                self.gap,
                self.reach,
                &|point| !self.held[point as usize] && !standing.left_out[point as usize],
                &|_| true,
            );
            (!contact.is_empty()).then_some(Sunk {
                standing: index,
                outer,
                contact,
            })
        });
        Attempt {
            sunk: sunk.collect(),
            positions,
        }
    }

    fn freedom(&self, point: u32) -> f32 {
        if self.held[point as usize] { 0.0 } else { 1.0 }
    }

    /// Moves every point by what all poses ask of it.
    fn eased(&self, from: &Attempt) -> Vec<Vec3> {
        let mut steps = vec![Vec3::ZERO; from.positions.len()];
        for sunk in &from.sunk {
            let moves = lifted(&sunk.outer, &sunk.contact, &self.around, &|point| {
                self.freedom(point)
            });
            let skins = &self.standings[sunk.standing].skins;
            for ((step, moved), skin) in steps.iter_mut().zip(moves).zip(skins) {
                let matrix = Mat3::from(skin.matrix3);
                if matrix.determinant().abs() < 1e-3 {
                    continue;
                }
                let moved = matrix.inverse() * moved;
                let direction = moved.normalize_or_zero();
                *step += direction * (moved.length() - step.dot(direction)).max(0.0);
            }
        }
        let places = from.positions.iter().zip(steps).zip(&self.start.positions);
        places
            .map(|((position, step), start)| {
                *start + (*position + step - *start).clamp_length_max(self.reach)
            })
            .collect()
    }

    /// The deepest spot of every connected piece.
    fn deepest(&self, attempt: &Attempt) -> BTreeMap<u32, f32> {
        let mut deepest: BTreeMap<u32, f32> = BTreeMap::new();
        for Sunk { outer, contact, .. } in &attempt.sunk {
            let sunken = contact
                .sunken
                .iter()
                .map(|sunken| (sunken.point, sunken.depth));
            let pokes = contact.pokes.iter().map(|poke| {
                let [corner, _, _] = outer.triangles()[poke.triangle as usize];
                (corner, poke.depth)
            });
            for (point, depth) in sunken.chain(pokes) {
                let known = deepest.entry(self.pieces[point as usize]).or_default();
                *known = known.max(depth);
            }
        }
        deepest
    }

    /// The best places that were found, and how many pieces stay as they were because nothing
    /// helped them.
    fn freed(&self) -> (Attempt, usize) {
        let mut current = self.attempt(self.start.positions.clone());
        let started = self.deepest(&current);
        let mut best: Option<Attempt> = None;
        let is_better = |attempt: &Attempt, best: &Option<Attempt>| {
            best.as_ref()
                .is_none_or(|best| attempt.depth() < best.depth())
        };
        for _ in 0..ROUNDS {
            if current.sunk.is_empty() {
                break;
            }
            let next = self.attempt(self.eased(&current));
            let before = std::mem::replace(&mut current, next);
            if is_better(&before, &best) {
                best = Some(before);
            }
        }
        let best = match best {
            Some(best) if best.depth() <= current.depth() => best,
            _ => current,
        };
        let stuck: BTreeSet<u32> = self
            .deepest(&best)
            .into_iter()
            .filter(|(piece, depth)| {
                let start = started.get(piece).copied().unwrap_or(0.0);
                *depth > self.gap * 2.0 && *depth > start * STUCK
            })
            .map(|(piece, _)| piece)
            .collect();
        if stuck.is_empty() {
            return (best, 0);
        }
        let mut positions = best.positions;
        for (point, position) in positions.iter_mut().enumerate() {
            if stuck.contains(&self.pieces[point]) {
                *position = self.start.positions[point];
            }
        }
        (self.attempt(positions), stuck.len())
    }

    /// Evens out where faces began to cut through each other, unless the layer sinks for it.
    fn untangled(&self, freed: Attempt) -> Attempt {
        let allowed = freed.depth() + self.gap * self.standings.len() as f32;
        let crossed = crossed_points(&self.start, &self.around);
        let mut trial = self.start.clone();
        trial.positions.clone_from(&freed.positions);
        let mut best = freed;
        for _ in 0..ROUNDS {
            let now = crossed_points(&trial, &self.around);
            let weights: Vec<f32> = now
                .iter()
                .zip(&crossed)
                .enumerate()
                .map(|(point, (now, before))| match *now && !*before {
                    true => self.freedom(point as u32),
                    false => 0.0,
                })
                .collect();
            if weights.iter().all(|weight| *weight == 0.0) {
                break;
            }
            let evening = Smoothing {
                iterations: 3,
                strength: 0.5,
                along_surface: false,
            };
            smooth(&mut trial, &weights, evening);
            let next = self.attempt(trial.positions.clone());
            if next.depth() > allowed {
                break;
            }
            best = next;
        }
        best
    }
}

impl Clear {
    fn standings(&self, bench: &Bench, swings: &[bool]) -> Told<Vec<Standing>> {
        let below = below(bench, &self.part, self.from.as_deref())?;
        let part = bench.bare(&self.part)?;
        let mut standings: Vec<Standing> = Vec::new();
        for (name, pose) in poses(bench, self.poses.as_ref())? {
            let stance = Stance::new(&bench.document, &pose);
            let mut joined = Joined::default();
            for surface in &below {
                let skins = stance.skins(&surface.place, bench.part(&surface.place)?);
                joined.add(skinned(&surface.positions, &skins), &surface.triangles);
            }
            let Some(inner) = joined.shell() else {
                continue;
            };
            let rest = standings.first().map_or(&inner, |rest| &rest.inner);
            let mut left_out = pressed(rest, &inner, &part.mesh.positions);
            if !standings.is_empty() {
                for (left_out, swings) in left_out.iter_mut().zip(swings) {
                    *left_out |= swings;
                }
            }
            standings.push(Standing {
                name,
                inner,
                left_out,
                skins: stance.skins(&self.part, &part),
            });
        }
        Ok(standings)
    }
}

impl Act for Clear {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let swings = swinging(&self.part, &bench.bare(&self.part)?);
        let standings = self.standings(bench, &swings)?;
        let start = bench.poly(&self.part)?;
        let held = match &self.hold {
            Some(hold) => bench.chosen(&self.part, &start, Some(hold))?.points,
            None => vec![false; start.point_count()],
        };
        let clearing = Clearing {
            shell: Shell::new(&start.positions, &start.triangulate().points(&start))
                .ok_or_else(|| format!("{} has no faces", self.part))?,
            standings,
            held,
            around: start.point_neighbours(),
            pieces: pieces(&start),
            gap: self.gap,
            reach: self.reach,
            start,
        };
        let (freed, stuck) = clearing.freed();
        let cleared = clearing.untangled(freed);
        if stuck > 0 {
            bench.note(format!(
                "{stuck} pieces of {} lie too deep to be pushed out and stay as they were; reshape them",
                self.part
            ));
        }
        let moves: Vec<Vec3> = cleared
            .positions
            .iter()
            .zip(&clearing.start.positions)
            .map(|(after, before)| *after - *before)
            .collect();
        bench.rework(&self.part, None, |mesh, _| {
            shift(mesh, &moves);
            Ok(())
        })?;
        if swings.contains(&true) {
            bench.note(format!(
                "what swings of {} was cleared at rest only; colliders keep it out while it moves",
                self.part
            ));
        }
        let remaining: Vec<String> = cleared
            .sunk
            .iter()
            .map(|sunk| {
                (
                    &clearing.standings[sunk.standing].name,
                    sunk.contact.depth(),
                )
            })
            .filter(|(_, depth)| *depth > self.gap * 1.5)
            .map(|(pose, depth)| format!("{:.1} mm in {pose}", (depth - self.gap) * 1000.0))
            .collect();
        let farthest = moves.iter().map(|moved| moved.length()).fold(0.0, f32::max);
        bench.note(match remaining.is_empty() {
            true => format!(
                "{} is clear in {} poses; points moved up to {:.1} mm",
                self.part,
                clearing.standings.len(),
                farthest * 1000.0
            ),
            false => format!(
                "{} still sinks {}; loosen it there, hide the skin below or change the weights",
                self.part,
                remaining.join(", ")
            ),
        });
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Wrap {
    part: PartRef,
    onto: Vec<PartRef>,
    #[serde(rename = "where")]
    wanted: Option<Where>,
    #[serde(default = "gap")]
    gap: f32,
    #[serde(default = "whole")]
    strength: f32,
}

fn whole() -> f32 {
    1.0
}

impl Act for Wrap {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let mut target = Polymesh::new();
        for place in &self.onto {
            let mut mesh = bench.shown(place)?;
            mesh.shape_keys = Default::default();
            target.append(&mesh);
        }
        let triangles = target.triangulate().points(&target);
        let shell = Shell::new(&target.positions, &triangles).ok_or("`onto` has no faces")?;
        bench.rework(&self.part, self.wanted.as_ref(), |mesh, chosen| {
            let moves: Vec<Vec3> = mesh
                .positions
                .iter()
                .zip(&chosen.points)
                .map(|(&position, chosen)| match shell.touch(position, 10.0) {
                    Some(touch) if *chosen => {
                        (touch.at + touch.normal * self.gap - position)
                            * self.strength.clamp(0.0, 1.0)
                    }
                    _ => Vec3::ZERO,
                })
                .collect();
            shift(mesh, &moves);
            Ok(())
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Hide {
    part: PartRef,
    under: Option<Vec<PartRef>>,
    #[serde(default = "far")]
    reach: f32,
    #[serde(default = "two")]
    rings: u32,
}

fn far() -> f32 {
    0.12
}

fn two() -> u32 {
    2
}

impl Act for Hide {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let lower = below(bench, &self.part, self.under.as_deref())?;
        let mesh = bench.shown(&self.part)?;
        let triangles = mesh.triangulate().points(&mesh);
        let tree = TriangleBvh::new(mesh.positions, triangles).map_err(words)?;
        let key = Key::new(format!(
            "under-{}-{}",
            self.part.owner.as_str(),
            self.part.part
        ))
        .map_err(words)?;
        let mut hidden = Vec::new();
        for surface in lower {
            let source = bench.shown(&surface.place)?;
            let normals = source.point_normals();
            let mut covered: Vec<bool> = surface
                .positions
                .iter()
                .zip(&normals)
                .map(|(&position, &normal)| {
                    Ray::new(position, normal)
                        .is_some_and(|ray| tree.ray_cast(&ray, self.reach, Culling::None).is_some())
                })
                .collect();
            for _ in 0..self.rings {
                let open = covered.clone();
                for face in 0..source.face_count() {
                    let points = source.face_verts(face);
                    if points.iter().any(|&point| !open[point as usize]) {
                        points
                            .iter()
                            .for_each(|&point| covered[point as usize] = false);
                    }
                }
            }
            let covered: Vec<bool> = (0..source.face_count())
                .map(|face| {
                    let points = source.face_verts(face);
                    points.iter().all(|&point| covered[point as usize])
                })
                .collect();
            let faces = edited_faces(bench, &surface.place, &covered)?;
            let part = bench
                .document
                .part_mut(&surface.place)
                .ok_or("the part is gone")?;
            let regions = &mut part.edited_mesh_mut().regions;
            if faces.is_empty() {
                regions.remove(&key);
                continue;
            }
            hidden.push(format!("{} faces of {}", faces.len(), surface.place));
            let region = Region {
                name: format!("Under {}", self.part),
                faces: faces.into(),
            };
            regions.insert(key.clone(), region);
            bench.definition(&self.part)?.covers.hide.insert(Selection {
                selected: Selected::Part(surface.place.clone()),
                region: Some(key.clone()),
            });
        }
        bench.document.drop_broken_references();
        bench.note(match hidden.is_empty() {
            true => format!("{} covers nothing completely", self.part),
            false => format!("{} hides {}", self.part, hidden.join(", ")),
        });
        Ok(())
    }
}

/// The ids of the edited faces whose finished ones are all marked.
fn edited_faces(bench: &Bench, place: &PartRef, marked: &[bool]) -> Told<Vec<u32>> {
    let part = bench.part(place)?;
    let edited = part.edited_mesh();
    let mut kept = vec![part.construction.is_none(); edited.face_count()];
    match &part.construction {
        None => kept.copy_from_slice(marked),
        Some(construction) => {
            let built = build(
                &bench.document,
                place,
                &construction.cage.to_polymesh(),
                &construction.modifiers,
                &partner_in(&bench.document),
                &mut StackCache::new(),
            )
            .ok_or("the part is gone")?;
            let mut is_open = vec![false; kept.len()];
            for (source, marked) in built.origins.faces.iter().zip(marked) {
                if let Some(source) = source {
                    kept[*source as usize] = true;
                    is_open[*source as usize] |= !marked;
                }
            }
            for (kept, is_open) in kept.iter_mut().zip(is_open) {
                *kept &= !is_open;
            }
        }
    }
    let faces = edited.faces.iter().zip(kept);
    Ok(faces.filter(|(_, kept)| *kept).map(|(&id, _)| id).collect())
}

/// The scope elements of a part are named in.
pub(crate) fn home(place: &PartRef) -> Scope {
    Scope::Part(place.clone())
}
