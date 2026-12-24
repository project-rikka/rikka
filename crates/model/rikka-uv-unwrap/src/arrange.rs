use std::collections::VecDeque;

use glam::{IVec2, Vec2, Vec3};
use rikka_polymesh::Polymesh;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::charts::{Chart, Unions};

/// The faces cannot lie in rows and columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the faces are not a grid of quads")]
pub struct NoGrid;

fn areas(mesh: &Polymesh, faces: &[u32], uvs: &[Vec2]) -> [f32; 2] {
    let mut sums = [0.0f32; 2];
    for &face in faces {
        let corners = mesh.face(face as usize);
        let first = corners.start;
        let signed: f32 = (first + 1..corners.end - 1)
            .map(|at| (uvs[at] - uvs[first]).perp_dot(uvs[at + 1] - uvs[first]) * 0.5)
            .sum();
        let at = |corner: usize| mesh.positions[mesh.corner_verts[corner] as usize];
        let surface: Vec3 = (first + 1..corners.end - 1)
            .map(|corner| (at(corner) - at(first)).cross(at(corner + 1) - at(first)) * 0.5)
            .sum();
        sums[0] += surface.length();
        sums[1] += signed.abs();
    }
    sums
}

/// How long a metre of the faces is in a map, or none when either has no area.
#[must_use]
pub fn density(mesh: &Polymesh, faces: &[u32], uvs: &[Vec2]) -> Option<f32> {
    let [surface, mapped] = areas(mesh, faces, uvs);
    let density = (mapped / surface).sqrt();
    (density.is_finite() && density > 0.0).then_some(density)
}

pub(crate) fn middle(places: &[Vec2]) -> Vec2 {
    let (low, high) = places
        .iter()
        .fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(low, high), at| {
            (low.min(*at), high.max(*at))
        });
    (low + high) * 0.5
}

/// Gives charts the same share of the image for the same surface. Their middles stay.
pub fn even_out(mesh: &Polymesh, charts: &[&Chart], uvs: &mut [Vec2]) {
    let faces: Vec<u32> = charts
        .iter()
        .flat_map(|chart| chart.faces.iter().copied())
        .collect();
    let Some(wanted) = density(mesh, &faces, uvs) else {
        return;
    };
    for chart in charts {
        if let Some(density) = density(mesh, &chart.faces, uvs) {
            let mut places = chart.read(uvs);
            let middle = middle(&places);
            for place in &mut places {
                *place = middle + (*place - middle) * (wanted / density);
            }
            chart.write(&places, uvs);
        }
    }
}

/// Joins charts along edges: the smaller chart comes to the larger one, turned and scaled to
/// fit, and the corners along the edges meet.
pub fn stitch(mesh: &Polymesh, charts: &[Chart], edges: &[u32], uvs: &mut [Vec2]) {
    let owners = mesh.corner_faces();
    let around = mesh.edge_corners();
    let mut chart_of = vec![usize::MAX; mesh.face_count()];
    for (index, chart) in charts.iter().enumerate() {
        for &face in &chart.faces {
            chart_of[face as usize] = index;
        }
    }
    let mut pairs: Vec<[u32; 2]> = Vec::new();
    for &edge in edges {
        let &[first, second] = around.get(edge as usize) else {
            continue;
        };
        let after = |corner: u32| {
            let face = owners[corner as usize] as usize;
            mesh.next_corner(face, corner as usize) as u32
        };
        if mesh.corner_verts[first as usize] != mesh.corner_verts[second as usize] {
            pairs.push([first, after(second)]);
            pairs.push([after(first), second]);
        }
    }
    let chart_at = |corner: u32| chart_of[owners[corner as usize] as usize];
    pairs.retain(|pair| pair.iter().all(|&corner| chart_at(corner) != usize::MAX));
    let mut groups: Vec<Vec<usize>> = (0..charts.len()).map(|chart| vec![chart]).collect();
    let mut group_of: Vec<usize> = (0..charts.len()).collect();
    let size = |group: &[usize]| -> usize {
        let charts = group.iter().map(|&chart| charts[chart].faces.len());
        charts.sum()
    };
    loop {
        let mut shared: FxHashMap<[usize; 2], usize> = FxHashMap::default();
        for pair in &pairs {
            let [a, b] = pair.map(|corner| group_of[chart_at(corner)]);
            if a != b {
                *shared.entry([a.min(b), a.max(b)]).or_default() += 1;
            }
        }
        let most = shared
            .into_iter()
            .max_by_key(|(pair, count)| (*count, std::cmp::Reverse(*pair)));
        let Some(([a, b], _)) = most else {
            break;
        };
        let (stays, comes) = match size(&groups[a]) >= size(&groups[b]) {
            true => (a, b),
            false => (b, a),
        };
        let touching: Vec<[Vec2; 2]> = pairs
            .iter()
            .filter_map(|&[one, other]| {
                let group = |corner: u32| group_of[chart_at(corner)];
                let at = |corner: u32| uvs[corner as usize];
                match (group(one), group(other)) {
                    (from, to) if (from, to) == (comes, stays) => Some([at(one), at(other)]),
                    (to, from) if (from, to) == (comes, stays) => Some([at(other), at(one)]),
                    _ => None,
                }
            })
            .collect();
        let move_over = fitted(&touching);
        let coming = std::mem::take(&mut groups[comes]);
        for &chart in &coming {
            let mut places = charts[chart].read(uvs);
            places
                .iter_mut()
                .for_each(|place| *place = move_over(*place));
            charts[chart].write(&places, uvs);
            group_of[chart] = stays;
        }
        groups[stays].extend(coming);
    }
    weld(mesh, charts, &pairs, uvs);
}

/// The turn, scale and shift that bring the first places nearest to the second ones.
fn fitted(pairs: &[[Vec2; 2]]) -> impl Fn(Vec2) -> Vec2 {
    let count = pairs.len().max(1) as f32;
    let middle = |side: usize| pairs.iter().map(|pair| pair[side]).sum::<Vec2>() / count;
    let (from, to) = (middle(0), middle(1));
    let (mut along, mut across, mut length) = (0.0, 0.0, 0.0);
    for [one, other] in pairs {
        let (one, other) = (*one - from, *other - to);
        along += one.dot(other);
        across += one.perp_dot(other);
        length += one.length_squared();
    }
    let turn = match length > 1e-12 && along.hypot(across) > 1e-12 {
        true => Vec2::new(along, across) / length,
        false => Vec2::X,
    };
    move |at| turn.rotate(at - from) + to
}

fn weld(mesh: &Polymesh, charts: &[Chart], pairs: &[[u32; 2]], uvs: &mut [Vec2]) {
    let mut place_of = vec![u32::MAX; mesh.corner_count()];
    let places: Vec<&Vec<u32>> = charts.iter().flat_map(|chart| &chart.places).collect();
    for (place, corners) in places.iter().enumerate() {
        for &corner in *corners {
            place_of[corner as usize] = place as u32;
        }
    }
    let mut unions = Unions::new(places.len());
    for pair in pairs {
        let [a, b] = pair.map(|corner| place_of[corner as usize]);
        unions.join(a, b);
    }
    let mut met: FxHashMap<u32, Vec<u32>> = FxHashMap::default();
    let touched: FxHashSet<u32> = pairs
        .iter()
        .flatten()
        .map(|&corner| place_of[corner as usize])
        .collect();
    for place in touched {
        met.entry(unions.root(place)).or_default().push(place);
    }
    for joined in met.values() {
        let at = |place: &u32| uvs[places[*place as usize][0] as usize];
        let middle = joined.iter().map(at).sum::<Vec2>() / joined.len() as f32;
        for &corner in joined.iter().flat_map(|&place| places[place as usize]) {
            uvs[corner as usize] = middle;
        }
    }
}

/// Lays the marked faces of a chart in straight rows and columns that are as wide as the edges
/// across them. The middle, the size and about the direction stay.
pub fn straighten(
    mesh: &Polymesh,
    chart: &Chart,
    marked: &[bool],
    uvs: &mut [Vec2],
) -> Result<(), NoGrid> {
    let faces = chart.faces.iter().copied();
    let faces: Vec<u32> = faces.filter(|&face| marked[face as usize]).collect();
    let Some(&seed) = faces.first() else {
        return Ok(());
    };
    if faces.iter().any(|&face| mesh.face_size(face as usize) != 4) {
        return Err(NoGrid);
    }
    let place_of = chart.place_of();
    let corners = |face: u32| -> [usize; 4] {
        let first = mesh.face(face as usize).start;
        [0, 1, 2, 3].map(|step| place_of[&((first + step) as u32)])
    };
    let mut across: FxHashMap<[usize; 2], u32> = FxHashMap::default();
    for &face in &faces {
        let ring = corners(face);
        for step in 0..4 {
            across.insert([ring[step], ring[(step + 1) % 4]], face);
        }
    }
    let mut cells: FxHashMap<usize, IVec2> = FxHashMap::default();
    let square = [IVec2::ZERO, IVec2::X, IVec2::ONE, IVec2::Y];
    cells.extend(corners(seed).into_iter().zip(square));
    let mut seen: FxHashSet<u32> = FxHashSet::from_iter([seed]);
    let mut waiting = VecDeque::from([seed]);
    while let Some(face) = waiting.pop_front() {
        let ring = corners(face);
        for step in 0..4 {
            let [near, far] = [ring[step], ring[(step + 1) % 4]];
            let Some(&next) = across.get(&[far, near]) else {
                continue;
            };
            let outwards = cells[&near] - cells[&ring[(step + 3) % 4]];
            let own = corners(next);
            let start = own.iter().position(|&place| place == far);
            let start = start.ok_or(NoGrid)?;
            let wanted = [
                (own[(start + 2) % 4], cells[&near] + outwards),
                (own[(start + 3) % 4], cells[&far] + outwards),
            ];
            for (place, cell) in wanted {
                if *cells.entry(place).or_insert(cell) != cell {
                    return Err(NoGrid);
                }
            }
            if seen.insert(next) {
                waiting.push_back(next);
            }
        }
    }
    if seen.len() != faces.len() {
        return Err(NoGrid);
    }
    let low = cells.values().copied().reduce(IVec2::min).ok_or(NoGrid)?;
    let high = cells.values().copied().reduce(IVec2::max).ok_or(NoGrid)?;
    let spans = high - low;
    let mut widths = [
        vec![(0.0f32, 0u32); spans.x as usize],
        vec![(0.0f32, 0u32); spans.y as usize],
    ];
    let point = |place: usize| {
        let corner = chart.places[place][0] as usize;
        mesh.positions[mesh.corner_verts[corner] as usize]
    };
    for &face in &faces {
        let ring = corners(face);
        for step in 0..4 {
            let ends = [ring[step], ring[(step + 1) % 4]];
            let [a, b] = ends.map(|place| cells[&place] - low);
            let (axis, at) = match a.x == b.x {
                true => (1, a.y.min(b.y)),
                false => (0, a.x.min(b.x)),
            };
            let (sum, count) = &mut widths[axis][at as usize];
            *sum += point(ends[0]).distance(point(ends[1]));
            *count += 1;
        }
    }
    let starts = widths.map(|widths| {
        let mut starts = vec![0.0f32];
        for (sum, count) in widths {
            let before = starts[starts.len() - 1];
            starts.push(before + sum / count.max(1) as f32);
        }
        starts
    });
    let old = chart.read(uvs);
    let ring = corners(seed);
    let heading = (old[ring[1]] - old[ring[0]]) - (old[ring[3]] - old[ring[2]]);
    let quarter = match heading.x.abs() >= heading.y.abs() {
        true => Vec2::new(1f32.copysign(heading.x), 0.0),
        false => Vec2::new(0.0, 1f32.copysign(heading.y)),
    };
    let scale = density(mesh, &faces, uvs).unwrap_or(1.0);
    let mut laid: Vec<(usize, Vec2)> = cells
        .iter()
        .map(|(&place, &cell)| {
            let cell = cell - low;
            let at = Vec2::new(starts[0][cell.x as usize], starts[1][cell.y as usize]);
            (place, quarter.rotate(at * scale))
        })
        .collect();
    let before: Vec<Vec2> = laid.iter().map(|(place, _)| old[*place]).collect();
    let after: Vec<Vec2> = laid.iter().map(|(_, at)| *at).collect();
    let back = middle(&before) - middle(&after);
    for (place, at) in laid.drain(..) {
        for &corner in &chart.places[place] {
            uvs[corner as usize] = at + back;
        }
    }
    Ok(())
}
