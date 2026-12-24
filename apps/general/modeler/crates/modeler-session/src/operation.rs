use std::collections::hash_map::Entry;

use glam::Vec3;
use rikka_mesh_bevel::{Affect, BevelOptions, bevel_selected};
use rikka_mesh_build::{
    Chain, Filling, Raise, Smoothing, bridge, fill, inset_faces, loop_cut, rims, smooth,
};
use rikka_mesh_edit::{
    EdgeId, EditMesh, FaceId, Flags, Geometry, SelectAction, SelectMode, VertId,
};
use rikka_mesh_reduce::{
    DeleteOptions, DeleteType, DissolveModeOptions, MergeOptions, MergeType, RemoveDoublesOptions,
    delete, dissolve_mode, merge, remove_doubles,
};
use rikka_polymesh::Polymesh;
use rustc_hash::FxHashMap;

use crate::extrude::{extrude, picked_faces, taken};
use crate::lay::Lay;
use crate::transform::{self, Transform};
use crate::{Told, words};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delete {
    Points,
    Edges,
    Faces,
    /// Leaves the edges and points around the faces.
    OnlyFaces,
    /// Takes elements away and joins the faces around them.
    Dissolve,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Merge {
    Middle,
    First,
    Last,
    /// Every island of picked edges into its own middle.
    Collapse,
    /// Points closer than this.
    Distance(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Seam,
    Sharp,
    /// Shades the picked faces smoothly.
    Smooth,
}

/// One change to what is picked. The values are what can be adjusted afterwards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Operation {
    Transform(Transform),
    Extrude {
        /// Along the normals.
        height: f32,
        shift: Vec3,
        individual: bool,
    },
    Inset {
        width: f32,
        depth: f32,
        individual: bool,
    },
    Bevel {
        width: f32,
        segments: u32,
        profile: f32,
        points: bool,
    },
    LoopCut {
        edge: EdgeId,
        cuts: u32,
        /// From -1 to 1, towards the ends of the edge.
        slide: f32,
    },
    Subdivide,
    Smooth {
        times: u32,
        strength: f32,
        along_surface: bool,
    },
    Delete(Delete),
    Merge(Merge),
    /// Closes the rim that is picked.
    Fill(Filling),
    Bridge {
        segments: u32,
    },
    Duplicate,
    Flip,
    /// Turns connected faces the same way, outwards.
    FaceOutwards,
    Mark {
        mark: Mark,
        on: bool,
    },
    Material(i32),
    /// Changes the UV map that is laid out.
    Lay(Lay),
}

impl Operation {
    /// Whether it may take long enough to be noticed on a large mesh.
    #[must_use]
    pub fn takes_long(&self) -> bool {
        matches!(
            self,
            Operation::Lay(Lay::Unwrap { .. } | Lay::Relax { .. } | Lay::Pack { .. })
        )
    }
}

fn on_polymesh(mesh: &EditMesh, change: impl FnOnce(&mut Polymesh)) -> Told<EditMesh> {
    let mode = mesh.select_mode();
    let mut changed = mesh.to_polymesh();
    change(&mut changed);
    let mut mesh = EditMesh::from_polymesh(&changed).map_err(words)?;
    mesh.set_select_mode(mode);
    Ok(mesh)
}

fn picked_edges(mesh: &EditMesh) -> Vec<EdgeId> {
    mesh.edges()
        .filter(|&edge| mesh.is_edge_selected(edge))
        .collect()
}

/// The open rims whose edges are all picked.
fn picked_rims(mesh: &EditMesh, whole: &Polymesh) -> Vec<Chain> {
    let is_picked = |[a, b]: [u32; 2]| {
        let edge = mesh.edge_between(VertId::new(a), VertId::new(b));
        edge.is_some_and(|edge| mesh.is_edge_selected(edge))
    };
    rims(whole)
        .into_iter()
        .filter(|rim| rim.edges().all(is_picked))
        .collect()
}

fn subdivided(mesh: &EditMesh) -> Told<EditMesh> {
    let faces = picked_faces(mesh);
    if faces.is_empty() {
        return Err("pick faces to subdivide".to_owned());
    }
    let mut split = mesh.clone();
    let mut middles: FxHashMap<EdgeId, VertId> = FxHashMap::default();
    for &face in &faces {
        for edge in mesh.face_edges_vec(FaceId::new(face)) {
            if let Entry::Vacant(middle) = middles.entry(edge) {
                let [a, _] = split.edge_verts(edge);
                let made = split.split_edge(edge, a, 0.5).map_err(words)?;
                middle.insert(made.vert);
            }
        }
    }
    let mut made = Vec::new();
    for &face in &faces {
        let id = FaceId::new(face);
        let corners = mesh.face_verts_vec(id);
        let edges = mesh.face_edges_vec(id);
        let middle = corners
            .iter()
            .map(|&corner| mesh.position(corner))
            .sum::<Vec3>()
            / corners.len() as f32;
        let centre = split.add_vert_like(middle, corners[0]).map_err(words)?;
        let sample = split.sample_face(id);
        let count = corners.len();
        for at in 0..count {
            let ring = [
                corners[at],
                middles[&edges[at]],
                centre,
                middles[&edges[(at + count - 1) % count]],
            ];
            let quad = split.new_face(&ring).example(id).create().map_err(words)?;
            split.interpolate_face_from_sample(quad, &sample, false);
            made.push(quad);
        }
        let share = 1.0 / corners.len() as f32;
        let around: Vec<(VertId, f32)> = corners.iter().map(|&corner| (corner, share)).collect();
        split.interpolate_vert_data(&around, centre);
        split.set_position(centre, middle);
        split.kill_face(id).map_err(words)?;
    }
    split.select_all(SelectAction::Deselect);
    for face in made {
        split.select_face(face, true);
    }
    split.update_normals();
    Ok(split)
}

fn face_outwards(mesh: &EditMesh) -> Told<EditMesh> {
    let whole = mesh.to_polymesh();
    let turned = whole.orientation().flipped;
    let faces = turned.iter().enumerate().filter(|(_, turned)| **turned);
    let mut mesh = mesh.clone();
    let faces: Vec<FaceId> = faces.map(|(face, _)| FaceId::new(face as u32)).collect();
    mesh.flip_faces(faces).map_err(words)?;
    mesh.update_normals();
    Ok(mesh)
}

fn loops_cut(mesh: &EditMesh, edge: EdgeId, cuts: u32, slide: f32) -> Told<EditMesh> {
    let cuts = cuts.max(1);
    let shares: Vec<f32> = (1..=cuts)
        .map(|cut| {
            let even = cut as f32 / (cuts + 1) as f32;
            let room = 1.0 / (cuts + 1) as f32;
            (even + slide.clamp(-1.0, 1.0) * room).clamp(1e-3, 1.0 - 1e-3)
        })
        .collect();
    let before = mesh.vert_count();
    let whole = mesh.to_polymesh();
    let reworked = loop_cut(&whole, edge.index(), &shares).map_err(words)?;
    let mode = mesh.select_mode();
    let mut cut = EditMesh::from_polymesh(&reworked.mesh).map_err(words)?;
    cut.set_select_mode(SelectMode::EDGE);
    cut.select_all(SelectAction::Deselect);
    let crossed = |vert: VertId| Some(vert.index().checked_sub(before)? / shares.len());
    let fresh: Vec<EdgeId> = cut
        .edges()
        .filter(|&edge| {
            let [a, b] = cut.edge_verts(edge).map(crossed);
            a.is_some() && b.is_some() && a != b
        })
        .collect();
    for edge in fresh {
        cut.select_edge(edge, true);
    }
    cut.set_select_mode(mode);
    Ok(cut)
}

/// Runs an operation. The ids of the mesh have to be its places, and of the answer too.
pub(crate) fn run(mesh: &EditMesh, operation: &Operation) -> Told<EditMesh> {
    let mut made = changed(mesh, operation)?;
    let is_packed = made.vert_count() == made.vert_capacity()
        && made.edge_count() == made.edge_capacity()
        && made.face_count() == made.face_capacity();
    if !is_packed {
        made = on_polymesh(&made, |_| {})?;
    }
    Ok(made)
}

fn changed(mesh: &EditMesh, operation: &Operation) -> Told<EditMesh> {
    let mut made = mesh.clone();
    match *operation {
        Operation::Transform(transform) => transform::apply(&mut made, &transform),
        Operation::Extrude {
            height,
            shift,
            individual,
        } => {
            let raise = match height {
                0.0 => Raise::Along(shift),
                height => Raise::Normals(height),
            };
            made = extrude(mesh, raise, individual)?;
            if height != 0.0 && shift != Vec3::ZERO {
                let mut along = Transform::around(Vec3::ZERO);
                along.shift = shift;
                transform::apply(&mut made, &along);
            }
        }
        Operation::Inset {
            width,
            depth,
            individual,
        } => {
            let faces = picked_faces(mesh);
            let inset = inset_faces(&mesh.to_polymesh(), &faces, width, depth, individual);
            made = taken(mesh.select_mode(), &faces, inset.map_err(words)?)?;
        }
        Operation::Bevel {
            width,
            segments,
            profile,
            points,
        } => {
            let options = BevelOptions {
                affect: match points {
                    true => Affect::Vertices,
                    false => Affect::Edges,
                },
                width,
                segments,
                profile_shape: profile,
                clamp_overlap: true,
                ..BevelOptions::default()
            };
            bevel_selected(&mut made, &options).map_err(words)?;
            made.update_normals();
        }
        Operation::LoopCut { edge, cuts, slide } => made = loops_cut(mesh, edge, cuts, slide)?,
        Operation::Subdivide => made = subdivided(mesh)?,
        Operation::Smooth {
            times,
            strength,
            along_surface,
        } => {
            let weights: Vec<f32> = mesh
                .verts()
                .map(|vert| {
                    if mesh.is_vert_selected(vert) {
                        1.0
                    } else {
                        0.0
                    }
                })
                .collect();
            let mut whole = mesh.to_polymesh();
            let smoothing = Smoothing {
                iterations: times,
                strength,
                along_surface,
            };
            smooth(&mut whole, &weights, smoothing);
            for vert in mesh.verts() {
                made.set_position(vert, whole.positions[vert.index()]);
            }
            made.update_normals();
        }
        Operation::Delete(what) => remove(&mut made, what)?,
        Operation::Merge(how) => join(&mut made, how)?,
        Operation::Fill(filling) => {
            let whole = mesh.to_polymesh();
            let rims = picked_rims(mesh, &whole);
            let rim = rims.first().ok_or("pick a whole open rim to fill")?;
            let filled = fill(&whole, rim, filling).map_err(words)?;
            let faces: Vec<u32> = filled.added.clone().collect();
            made = picked_anew(mesh, &filled.mesh, &faces)?;
        }
        Operation::Bridge { segments } => {
            let whole = mesh.to_polymesh();
            let rims = picked_rims(mesh, &whole);
            let [first, second] = &rims[..] else {
                return Err("pick exactly two open rims to bridge".to_owned());
            };
            let bridged = bridge(&whole, first, second, segments.max(1)).map_err(words)?;
            let faces: Vec<u32> = bridged.added.clone().collect();
            made = picked_anew(mesh, &bridged.mesh, &faces)?;
        }
        Operation::Duplicate => {
            let mut picked = Geometry::new();
            picked
                .verts
                .extend(mesh.verts().filter(|&vert| mesh.is_vert_selected(vert)));
            picked.edges.extend(picked_edges(mesh));
            let faces = picked_faces(mesh);
            picked
                .faces
                .extend(faces.iter().map(|&face| FaceId::new(face)));
            if picked.is_empty() {
                return Err("nothing is picked".to_owned());
            }
            let copies = made.duplicate(&picked);
            for vert in picked.verts.iter() {
                made.select_vert(vert, false);
            }
            for vert in picked.verts.iter() {
                if let Some(copy) = copies.verts.copied(vert) {
                    made.select_vert(copy, true);
                }
            }
            made.select_mode_flush();
        }
        Operation::Flip => {
            let faces = picked_faces(mesh);
            made.flip_faces(faces.into_iter().map(FaceId::new))
                .map_err(words)?;
            made.update_normals();
        }
        Operation::FaceOutwards => made = face_outwards(mesh)?,
        Operation::Mark { mark, on } => match mark {
            Mark::Smooth => {
                for face in picked_faces(mesh) {
                    made.set_face_flag(FaceId::new(face), Flags::SMOOTH, on);
                }
            }
            Mark::Seam | Mark::Sharp => {
                let flag = match mark {
                    Mark::Seam => Flags::SEAM,
                    _ => Flags::SHARP,
                };
                for edge in picked_edges(mesh) {
                    made.set_edge_flag(edge, flag, on);
                }
            }
        },
        Operation::Material(slot) => {
            for face in picked_faces(mesh) {
                made.set_face_material(FaceId::new(face), slot);
            }
        }
        Operation::Lay(_) => {}
    }
    Ok(made)
}

fn picked_anew(before: &EditMesh, whole: &Polymesh, faces: &[u32]) -> Told<EditMesh> {
    let mode = before.select_mode();
    let mut mesh = EditMesh::from_polymesh(whole).map_err(words)?;
    mesh.set_select_mode(SelectMode::FACE);
    mesh.select_all(SelectAction::Deselect);
    for &face in faces {
        mesh.select_face(FaceId::new(face), true);
    }
    mesh.convert_select_mode(SelectMode::FACE, mode);
    mesh.set_select_mode(mode);
    Ok(mesh)
}

fn remove(mesh: &mut EditMesh, what: Delete) -> Told<()> {
    let kind = match what {
        Delete::Points => DeleteType::Verts,
        Delete::Edges => DeleteType::Edges,
        Delete::Faces => DeleteType::Faces,
        Delete::OnlyFaces => DeleteType::OnlyFaces,
        Delete::Dissolve => {
            return dissolve_mode(mesh, &DissolveModeOptions::default())
                .map(drop)
                .map_err(words);
        }
    };
    delete(mesh, &DeleteOptions { kind })
        .map(drop)
        .map_err(words)
}

fn join(mesh: &mut EditMesh, how: Merge) -> Told<()> {
    let kind = match how {
        Merge::Middle => MergeType::Center,
        Merge::First => MergeType::First,
        Merge::Last => MergeType::Last,
        Merge::Collapse => MergeType::Collapse,
        Merge::Distance(threshold) => {
            let options = RemoveDoublesOptions {
                threshold,
                ..RemoveDoublesOptions::default()
            };
            return remove_doubles(mesh, &options).map(drop).map_err(words);
        }
    };
    let options = MergeOptions {
        kind,
        ..MergeOptions::default()
    };
    merge(mesh, &options).map(drop).map_err(words)
}
