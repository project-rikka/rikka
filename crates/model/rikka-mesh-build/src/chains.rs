use rikka_polymesh::Polymesh;
use rustc_hash::FxHashMap;

/// Points joined one after the other. A rim runs the way its faces do, so a face that closes it
/// has to run against it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chain {
    pub points: Vec<u32>,
    pub closed: bool,
}

impl Chain {
    #[must_use]
    pub fn edge_count(&self) -> usize {
        match self.closed {
            true => self.points.len(),
            false => self.points.len().saturating_sub(1),
        }
    }

    pub fn edges(&self) -> impl Iterator<Item = [u32; 2]> + '_ {
        (0..self.edge_count())
            .map(|at| [self.points[at], self.points[(at + 1) % self.points.len()]])
    }
}

/// The open rims of the mesh.
#[must_use]
pub fn rims(mesh: &Polymesh) -> Vec<Chain> {
    rims_of(mesh, &vec![true; mesh.face_count()])
}

/// The edges where the marked faces end, as chains in the direction of those faces.
#[must_use]
pub fn rims_of(mesh: &Polymesh, faces: &[bool]) -> Vec<Chain> {
    let mut users = vec![0u32; mesh.edge_count()];
    for face in (0..mesh.face_count()).filter(|&face| faces[face]) {
        for corner in mesh.face(face) {
            users[mesh.corner_edges[corner] as usize] += 1;
        }
    }
    let mut directed = Vec::new();
    for face in (0..mesh.face_count()).filter(|&face| faces[face]) {
        for corner in mesh.face(face) {
            if users[mesh.corner_edges[corner] as usize] == 1 {
                let next = mesh.next_corner(face, corner);
                directed.push([mesh.corner_verts[corner], mesh.corner_verts[next]]);
            }
        }
    }
    chained(&directed)
}

fn chained(edges: &[[u32; 2]]) -> Vec<Chain> {
    let mut leaving: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
    let mut arriving: FxHashMap<u32, usize> = FxHashMap::default();
    for (index, [from, to]) in edges.iter().enumerate() {
        leaving.entry(*from).or_default().push(index);
        *arriving.entry(*to).or_default() += 1;
    }
    let mut used = vec![false; edges.len()];
    let mut chains = Vec::new();
    let is_start = |index: usize| !arriving.contains_key(&edges[index][0]);
    let order = (0..edges.len())
        .filter(|&index| is_start(index))
        .chain((0..edges.len()).filter(|&index| !is_start(index)));
    for first in order {
        if used[first] {
            continue;
        }
        used[first] = true;
        let mut points = vec![edges[first][0], edges[first][1]];
        let mut closed = false;
        loop {
            let last = points[points.len() - 1];
            if last == points[0] {
                points.pop();
                closed = true;
                break;
            }
            let next = leaving
                .get(&last)
                .into_iter()
                .flatten()
                .copied()
                .find(|&index| !used[index]);
            let Some(next) = next else {
                break;
            };
            used[next] = true;
            points.push(edges[next][1]);
        }
        chains.push(Chain { points, closed });
    }
    chains
}

/// The edges that carry on straight from this one across points where four edges meet.
#[must_use]
pub fn edge_loop(mesh: &Polymesh, edge: usize) -> Vec<u32> {
    let point_edges = mesh.point_edges();
    let edge_faces = mesh.edge_faces();
    let follow = |edge: usize, point: u32| -> Option<usize> {
        let around = point_edges.get(point as usize);
        let own = edge_faces.get(edge);
        let shares = |other: &&u32| {
            edge_faces
                .get(**other as usize)
                .iter()
                .any(|face| own.contains(face))
        };
        let mut across = around
            .iter()
            .filter(|&&other| other as usize != edge)
            .filter(|other| !shares(other));
        let is_rim = own.len() == 1;
        match (is_rim, across.next(), across.next()) {
            (false, Some(&next), None) if around.len() == 4 => Some(next as usize),
            (true, ..) => around
                .iter()
                .copied()
                .find(|&other| other as usize != edge && edge_faces.get(other as usize).len() == 1)
                .map(|other| other as usize),
            _ => None,
        }
    };
    let mut found = vec![edge as u32];
    for start in mesh.edges[edge] {
        let (mut current, mut point) = (edge, start);
        while let Some(next) = follow(current, point) {
            if found.contains(&(next as u32)) {
                break;
            }
            found.push(next as u32);
            let [a, b] = mesh.edges[next];
            point = if a == point { b } else { a };
            current = next;
        }
    }
    found
}
