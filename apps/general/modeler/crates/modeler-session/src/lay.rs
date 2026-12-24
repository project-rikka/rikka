use glam::Vec2;
use rikka_mesh_edit::{EditMesh, FaceId};
use rikka_polymesh::Polymesh;
use rikka_uv_unwrap::{
    Chart, FOLD, Laying, Packing, Pins, cut_folds, even_out, lay_out, pack, relax, stitch,
    straighten,
};

use crate::layout::Layout;
use crate::session::State;
use crate::transform::{self, Transform};
use crate::{Told, words};

const USUAL_NAME: &str = "uv";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    U,
    V,
}

/// One change to a UV map. Lengths are shares of the image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lay {
    Transform(Transform),
    /// Lays the picked faces out anew along their seams.
    Unwrap {
        /// Marks more seams where the surface needs them.
        finds_seams: bool,
        margin: f32,
    },
    /// Evens out the stretch around what is not picked.
    Relax {
        rounds: u32,
    },
    /// Fits charts into the image.
    Pack {
        margin: f32,
        turns: bool,
    },
    /// Gives charts the same share of the image for the same surface.
    EvenOut,
    /// Lays quads in straight rows and columns.
    Straighten,
    /// Puts everything picked on one line.
    Align(Along),
    /// Joins charts along the picked edges.
    Stitch,
    /// Parts the picked faces from those around them.
    TearOff,
    Pin(bool),
}

fn laid(state: &State) -> Told<&Layout> {
    let layout = state.layout.as_ref();
    layout.ok_or_else(|| "the part has no UV map; unwrap it first".to_owned())
}

/// The charts something is picked of, or all when nothing is.
fn picked_charts<'a>(charts: &'a [Chart], picked: &[bool]) -> Vec<&'a Chart> {
    let has_picked = |chart: &&Chart| {
        let mut corners = chart.places.iter().flatten();
        corners.any(|&corner| picked[corner as usize])
    };
    let held: Vec<&Chart> = charts.iter().filter(has_picked).collect();
    match held.is_empty() {
        true => charts.iter().collect(),
        false => held,
    }
}

fn picked_faces(mesh: &EditMesh) -> Vec<bool> {
    mesh.faces()
        .map(|face| mesh.is_face_selected(face))
        .collect()
}

fn unwrapped(state: &State, uv: Option<&str>, finds_seams: bool, margin: f32) -> Told<State> {
    let mut mesh = state.mesh.clone();
    let whole = mesh.to_polymesh();
    let picked = picked_faces(&mesh);
    let faces: Vec<u32> = (0..whole.face_count() as u32)
        .filter(|&face| picked[face as usize])
        .collect();
    if faces.is_empty() {
        return Err("pick the faces to unwrap".to_owned());
    }
    let name = uv.unwrap_or(USUAL_NAME);
    let mut uvs = match whole.uv_map(name) {
        Some(uvs) => uvs.to_vec(),
        None => {
            mesh.add_uv_map(name).map_err(words)?;
            vec![Vec2::ZERO; whole.corner_count()]
        }
    };
    let mut cuts = whole
        .uv_seams()
        .map_or_else(|| vec![false; whole.edge_count()], <[bool]>::to_vec);
    if finds_seams {
        cut_folds(&whole, &mut cuts, Some(FOLD), |face| picked[face]);
    }
    let laying = Laying {
        may_cut: finds_seams,
        packing: Packing {
            margin,
            turns: true,
        },
    };
    lay_out(
        &whole,
        &faces,
        &mut cuts,
        &mut uvs,
        whole.uv_pins(name),
        laying,
    );
    let edges: Vec<_> = mesh.edges().collect();
    for (edge, cut) in edges.into_iter().zip(cuts) {
        if cut {
            mesh.set_edge_seam(edge, true);
        }
    }
    write(&mut mesh, name, &uvs);
    let layout = Layout::new(&mesh, name);
    Ok(State { mesh, layout })
}

fn write(mesh: &mut EditMesh, uv: &str, uvs: &[Vec2]) {
    let loops: Vec<_> = mesh
        .faces()
        .flat_map(|face| mesh.face_loops_vec(face))
        .collect();
    if let Some(values) = mesh.loop_uvs_mut(uv) {
        for (corner, uv) in loops.into_iter().zip(uvs) {
            values[corner.index()] = *uv;
        }
    }
}

fn relaxed(whole: &Polymesh, layout: &Layout, uvs: &mut [Vec2], rounds: u32) -> Told<()> {
    let picked = layout.picked();
    let pinned = whole.uv_pins(layout.uv());
    let is_free = |corner: usize| picked[corner] && pinned.is_none_or(|pinned| !pinned[corner]);
    let has_picked = picked.contains(&true);
    let held: Vec<bool> = (0..picked.len())
        .map(|corner| match has_picked {
            true => !is_free(corner),
            false => pinned.is_some_and(|pinned| pinned[corner]),
        })
        .collect();
    let before = uvs.to_vec();
    let pins = Pins {
        held: &held,
        uvs: &before,
    };
    for chart in picked_charts(layout.charts(), &picked) {
        let places = relax(whole, chart, pins, rounds as usize).map_err(words)?;
        chart.write(&places, uvs);
    }
    Ok(())
}

fn stitched(state: &State, layout: &Layout) -> Told<State> {
    let mut mesh = state.mesh.clone();
    let mut edges = layout.picked_edges();
    edges.retain(|&edge| mesh.edge_face_count(edge) == 2);
    if edges.is_empty() {
        return Err("pick the edges to join along".to_owned());
    }
    let mut uvs = layout.uvs();
    let listed: Vec<u32> = edges.iter().map(|edge| edge.raw()).collect();
    stitch(&mesh.to_polymesh(), layout.charts(), &listed, &mut uvs);
    for edge in edges {
        mesh.set_edge_seam(edge, false);
    }
    write(&mut mesh, layout.uv(), &uvs);
    rebuilt(mesh, layout.uv(), &layout.picked())
}

fn rebuilt(mesh: EditMesh, uv: &str, picked: &[bool]) -> Told<State> {
    let mut layout = Layout::new(&mesh, uv).ok_or("the UV map cannot be laid out")?;
    layout.pick(picked);
    Ok(State {
        mesh,
        layout: Some(layout),
    })
}

fn torn_off(state: &State, layout: &Layout) -> Told<State> {
    let mut mesh = state.mesh.clone();
    let picked = picked_faces(layout.mesh());
    if !picked.contains(&true) {
        return Err("pick the faces to part".to_owned());
    }
    let rims: Vec<_> = mesh
        .edges()
        .filter(|&edge| {
            let mut faces = mesh.edge_faces(edge).map(|face| picked[face.index()]);
            let first = faces.next();
            faces.any(|picked| Some(picked) != first)
        })
        .collect();
    for edge in rims {
        mesh.set_edge_seam(edge, true);
    }
    let corners: Vec<bool> = mesh
        .faces()
        .flat_map(|face: FaceId| vec![picked[face.index()]; mesh.face_len(face)])
        .collect();
    rebuilt(mesh, layout.uv(), &corners)
}

pub(crate) fn run(state: &State, uv: Option<&str>, lay: &Lay) -> Told<State> {
    if let Lay::Unwrap {
        finds_seams,
        margin,
    } = *lay
    {
        return unwrapped(state, uv, finds_seams, margin.clamp(0.0, 0.1));
    }
    let layout = laid(state)?;
    match lay {
        Lay::Stitch => return stitched(state, layout),
        Lay::TearOff => return torn_off(state, layout),
        _ => {}
    }
    let mut mesh = state.mesh.clone();
    let mut changed = layout.clone();
    match *lay {
        Lay::Transform(transform) => transform::apply(changed.mesh_mut(), &transform),
        Lay::Pin(on) => changed.pin(&mut mesh, on),
        _ => {
            let whole = mesh.to_polymesh();
            let mut uvs = layout.uvs();
            let picked = layout.picked();
            tended(&whole, layout, &picked, *lay, &mut uvs)?;
            changed.place(&uvs);
        }
    }
    write(&mut mesh, changed.uv(), &changed.uvs());
    Ok(State {
        mesh,
        layout: Some(changed),
    })
}

fn tended(
    whole: &Polymesh,
    layout: &Layout,
    picked: &[bool],
    lay: Lay,
    uvs: &mut [Vec2],
) -> Told<()> {
    let charts = picked_charts(layout.charts(), picked);
    match lay {
        Lay::Relax { rounds } => relaxed(whole, layout, uvs, rounds.clamp(1, 500))?,
        Lay::Pack { margin, turns } => {
            let mut places: Vec<Vec<Vec2>> = charts.iter().map(|chart| chart.read(uvs)).collect();
            let margin = margin.clamp(0.0, 0.1);
            pack(&mut places, Packing { margin, turns });
            for (chart, places) in charts.iter().zip(&places) {
                chart.write(places, uvs);
            }
        }
        Lay::EvenOut => even_out(whole, &charts, uvs),
        Lay::Straighten => {
            let faces = picked_faces(layout.mesh());
            if !faces.contains(&true) {
                return Err("pick the quads to straighten".to_owned());
            }
            for chart in charts {
                straighten(whole, chart, &faces, uvs).map_err(words)?;
            }
        }
        Lay::Align(along) => {
            let axis = match along {
                Along::U => 1,
                Along::V => 0,
            };
            let held = uvs.iter().zip(picked).filter(|(_, picked)| **picked);
            let (low, high) = held.fold(
                (f32::INFINITY, f32::NEG_INFINITY),
                |(low, high), (at, _)| (low.min(at[axis]), high.max(at[axis])),
            );
            for (at, _) in uvs.iter_mut().zip(picked).filter(|(_, picked)| **picked) {
                at[axis] = (low + high) * 0.5;
            }
        }
        Lay::Transform(_) | Lay::Unwrap { .. } | Lay::Stitch | Lay::TearOff | Lay::Pin(_) => {}
    }
    Ok(())
}
