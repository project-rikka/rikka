use std::collections::{BTreeSet, HashMap, HashSet};

use glam::{IVec3, Vec3};
use rikka_model_core::Model;
use rikka_physics_tailor::{ClothAsset, Limb, PieceKind};

const CELL: f32 = 0.03;
const SHOWN_BIRTHS: usize = 24;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Piece(usize),
    Body,
}

struct Span {
    surface: Surface,
    ends: [usize; 2],
    free: bool,
}

struct Birth {
    time: f32,
    span: u32,
    face: u32,
    speed: f32,
    room: f32,
    lag: f32,
}

struct Face {
    surface: Surface,
    corners: [usize; 3],
    free: bool,
}

#[derive(Clone, Copy, Default)]
struct Count {
    own: u32,
    others: u32,
    body: u32,
}

impl Count {
    fn total(self) -> u32 {
        self.own + self.others + self.body
    }
}

pub(crate) struct Crossings {
    spans: Vec<Span>,
    faces: Vec<Face>,
    at_rest: HashSet<(u32, u32)>,
    resting: Vec<Count>,
    samples: Vec<(f32, Vec<Count>)>,
    crossed: HashSet<usize>,
    births: Vec<Birth>,
    first_body: usize,
    inherent: Vec<bool>,
    loose: Vec<u32>,
    limbs: Vec<Option<Limb>>,
    previous: Vec<Vec3>,
    met: Vec<u32>,
    lags: Vec<f32>,
}

impl Crossings {
    pub(crate) fn new(asset: &ClothAsset) -> Crossings {
        let mut spans = Vec::new();
        let mut faces = Vec::new();
        let mut rest = Vec::new();
        for (index, (piece, range)) in crate::piece_ranges(asset).enumerate() {
            rest.extend(piece.particles.iter().map(|particle| particle.rest));
            if piece.kind == PieceKind::Sheet {
                add(
                    Surface::Piece(index),
                    piece.triangles.iter().copied(),
                    range.start,
                    |at| !piece.particles[at - range.start].pinned,
                    &mut spans,
                    &mut faces,
                );
            } else {
                spans.extend(piece.strand_nodes.iter().filter_map(|node| {
                    let [from, to] = [node.along[0], node.origin];
                    let free = |end: u32| !piece.particles[end as usize].pinned;
                    (from != to).then(|| Span {
                        surface: Surface::Piece(index),
                        ends: [from, to].map(|end| range.start + end as usize),
                        free: free(from) || free(to),
                    })
                }));
            }
        }
        let first = rest.len();
        rest.extend(asset.body.vertices.iter().map(|vertex| vertex.rest));
        add(
            Surface::Body,
            asset.body.surfaces(),
            first,
            |_| false,
            &mut spans,
            &mut faces,
        );
        let mut crossings = Crossings {
            spans,
            faces,
            at_rest: HashSet::new(),
            resting: Vec::new(),
            samples: Vec::new(),
            crossed: HashSet::new(),
            births: Vec::new(),
            first_body: first,
            inherent: asset
                .pieces
                .iter()
                .flat_map(|piece| &piece.particles)
                .map(|particle| particle.pinned || particle.clearance < 0.0)
                .collect(),
            loose: Vec::new(),
            limbs: asset
                .body
                .vertices
                .iter()
                .map(|vertex| {
                    let strongest = (0..vertex.weights.len())
                        .max_by(|a, b| vertex.weights[*a].total_cmp(&vertex.weights[*b]))?;
                    asset.limbs.get(vertex.joints[strongest].index()).copied()?
                })
                .collect(),
            previous: Vec::new(),
            met: Vec::new(),
            lags: Vec::new(),
        };
        crossings.at_rest = crossings.pairs(&rest).into_iter().collect();
        let embedded: Vec<usize> = crossings
            .at_rest
            .iter()
            .flat_map(|&(span, face)| crossings.involved(span, face).collect::<Vec<_>>())
            .collect();
        for at in embedded {
            crossings.inherent[at] = true;
        }
        crossings.resting = crossings.count(asset.pieces.len(), crossings.at_rest.iter().copied());
        crossings
    }

    pub(crate) fn observe(
        &mut self,
        time: f32,
        pieces: usize,
        positions: &[Vec3],
        body: &[Vec3],
        held: &[Vec3],
    ) {
        let points: Vec<Vec3> = positions.iter().chain(body).copied().collect();
        let pairs = self.pairs(&points);
        let met: Vec<Vec3> = positions.iter().chain(held).copied().collect();
        let met_pairs = self.pairs(&met);
        let sewn_in = self.sewn_in(&met_pairs);
        let mut crossed = HashSet::new();
        let mut loose_met = 0;
        for &(span, face) in &met_pairs {
            let involved: Vec<usize> = self.involved(span, face).collect();
            if !involved.iter().any(|at| sewn_in[*at]) {
                loose_met += 1;
                if !involved.iter().any(|at| self.crossed.contains(at)) {
                    self.births.push(Birth {
                        time,
                        span,
                        face,
                        speed: self.body_speed(span, face, &points),
                        room: self.room(span, face, &met),
                        lag: self
                            .body_corners(span, face)
                            .into_iter()
                            .map(|at| points[at].distance(met[at]))
                            .fold(0.0, f32::max),
                    });
                }
            }
            crossed.extend(involved);
        }
        self.crossed = crossed;
        self.met.push(loose_met);
        let sewn_in = self.sewn_in(&pairs);
        self.lags.push(
            body.iter()
                .zip(held)
                .map(|(drawn, held)| drawn.distance(*held))
                .fold(0.0, f32::max),
        );
        let loose = pairs
            .iter()
            .filter(|&&(span, face)| !self.involved(span, face).any(|at| sewn_in[at]))
            .count();
        self.loose.push(loose as u32);
        self.previous.clone_from(&points);
        let fresh = pairs
            .into_iter()
            .filter(|pair| !self.at_rest.contains(pair));
        let counts = self.count(pieces, fresh);
        self.samples.push((time, counts));
    }

    pub(crate) fn describe_rest(&self, asset: &ClothAsset, model: &Model) {
        let count = asset.body.vertices.len();
        let mut parts: Vec<usize> = (0..count).collect();
        fn root(parts: &mut [usize], mut at: usize) -> usize {
            while parts[at] != at {
                parts[at] = parts[parts[at]];
                at = parts[at];
            }
            at
        }
        for corners in asset.body.surfaces() {
            for end in &corners[1..] {
                let (a, b) = (
                    root(&mut parts, corners[0] as usize),
                    root(&mut parts, *end as usize),
                );
                parts[a.max(b)] = a.min(b);
            }
        }
        let skin = asset.body.triangles.len();
        let mut sizes: HashMap<usize, [usize; 2]> = HashMap::new();
        for (index, corners) in asset.body.surfaces().enumerate() {
            let part = root(&mut parts, corners[0] as usize);
            sizes.entry(part).or_default()[usize::from(index >= skin)] += 1;
        }
        let mut met: HashMap<(usize, usize), usize> = HashMap::new();
        for &(span, face) in &self.at_rest {
            let Some(&corner) = self.body_corners(span, face).first() else {
                continue;
            };
            let part = root(&mut parts, corner - self.first_body);
            let piece = match (
                self.spans[span as usize].surface,
                self.faces[face as usize].surface,
            ) {
                (Surface::Piece(piece), _) | (_, Surface::Piece(piece)) => piece,
                (Surface::Body, Surface::Body) => continue,
            };
            *met.entry((piece, part)).or_default() += 1;
        }
        let mut met: Vec<_> = met.into_iter().collect();
        met.sort_by_key(|((piece, part), count)| (*piece, std::cmp::Reverse(*count), *part));
        println!("\ncrossed at rest");
        for ((piece, part), count) in met {
            let vertex = &asset.body.vertices[part];
            let [skin, worn] = sizes[&part];
            println!(
                "  {:<24} {count:>4} by a body part of {skin} skin and {worn} worn triangles on {} at {:.2}",
                asset.pieces[piece].name,
                model.nodes[vertex.joints[0].index()].name,
                vertex.rest,
            );
        }
    }

    fn sewn_in(&self, pairs: &[(u32, u32)]) -> Vec<bool> {
        let mut sewn_in = self.inherent.clone();
        for &(span, face) in pairs {
            let involved: Vec<usize> = self.involved(span, face).collect();
            if involved.iter().any(|at| self.inherent[*at]) {
                for at in involved {
                    sewn_in[at] = true;
                }
            }
        }
        sewn_in
    }

    fn body_corners(&self, span: u32, face: u32) -> Vec<usize> {
        let span = &self.spans[span as usize];
        if span.surface == Surface::Body {
            return span.ends.to_vec();
        }
        let face = &self.faces[face as usize];
        match face.surface {
            Surface::Body => face.corners.to_vec(),
            Surface::Piece(_) => Vec::new(),
        }
    }

    fn body_speed(&self, span: u32, face: u32, points: &[Vec3]) -> f32 {
        self.body_corners(span, face)
            .into_iter()
            .filter_map(|at| Some(points[at].distance(*self.previous.get(at)?) * crate::RATE))
            .fold(0.0, f32::max)
    }

    fn room(&self, span: u32, face: u32, points: &[Vec3]) -> f32 {
        let corners = self.body_corners(span, face);
        let Some(&first) = corners.first() else {
            return f32::INFINITY;
        };
        let limb = self.limbs[first - self.first_body];
        let at = corners.iter().map(|at| points[*at]).sum::<Vec3>() / corners.len() as f32;
        points[self.first_body..]
            .iter()
            .zip(&self.limbs)
            .filter(|(_, other)| **other != limb)
            .map(|(point, _)| point.distance(at))
            .fold(f32::INFINITY, f32::min)
    }

    fn involved(&self, span: u32, face: u32) -> impl Iterator<Item = usize> {
        let ends = self.spans[span as usize].ends;
        let corners = self.faces[face as usize].corners;
        let first_body = self.first_body;
        ends.into_iter()
            .chain(corners)
            .filter(move |at| *at < first_body)
    }

    fn describe_births(&self, asset: &ClothAsset) {
        let owners: Vec<(usize, usize)> = crate::piece_ranges(asset)
            .enumerate()
            .flat_map(|(index, (_, range))| (0..range.len()).map(move |local| (index, local)))
            .collect();
        println!(
            "{} loose crossings were born away from earlier ones",
            self.births.len()
        );
        for birth in self.births.iter().take(SHOWN_BIRTHS) {
            let named = |at: &usize| match owners.get(*at) {
                Some(&(piece, local)) => {
                    let particle = &asset.pieces[piece].particles[local];
                    format!(
                        "{piece}:{local}{} {:+.0}mm",
                        if particle.pinned { " pinned" } else { "" },
                        particle.clearance * 1000.0,
                    )
                }
                None => format!("body {}", at - self.first_body),
            };
            let list = |at: &[usize]| at.iter().map(named).collect::<Vec<_>>().join(", ");
            println!(
                "  {:.2} s  body {:.1} m/s, {:.1} mm behind, other limb {:.0} mm away  edge [{}] through [{}]",
                birth.time,
                birth.speed,
                birth.lag * 1000.0,
                birth.room * 1000.0,
                list(&self.spans[birth.span as usize].ends),
                list(&self.faces[birth.face as usize].corners),
            );
        }
    }

    fn count(&self, pieces: usize, pairs: impl Iterator<Item = (u32, u32)>) -> Vec<Count> {
        let mut counts = vec![Count::default(); pieces];
        for (span, face) in pairs {
            let surfaces = (
                self.spans[span as usize].surface,
                self.faces[face as usize].surface,
            );
            match surfaces {
                (Surface::Piece(piece), Surface::Body) | (Surface::Body, Surface::Piece(piece)) => {
                    counts[piece].body += 1;
                }
                (Surface::Piece(one), Surface::Piece(other)) if one == other => {
                    counts[one].own += 1;
                }
                (Surface::Piece(one), Surface::Piece(_)) => counts[one].others += 1,
                (Surface::Body, Surface::Body) => {}
            }
        }
        counts
    }

    fn pairs(&self, points: &[Vec3]) -> Vec<(u32, u32)> {
        let mut cells: HashMap<IVec3, Vec<u32>> = HashMap::new();
        for (index, face) in self.faces.iter().enumerate() {
            let (low, high) = bounds(face.corners.map(|corner| points[corner]));
            for cell in covered(low, high) {
                cells.entry(cell).or_default().push(index as u32);
            }
        }
        let mut found = Vec::new();
        let mut near = Vec::new();
        for (index, span) in self.spans.iter().enumerate() {
            let [p, q] = span.ends.map(|end| points[end]);
            let (low, high) = bounds([p, q]);
            near.clear();
            for cell in covered(low, high) {
                near.extend(cells.get(&cell).into_iter().flatten().copied());
            }
            near.sort_unstable();
            near.dedup();
            for &at in &near {
                let face = &self.faces[at as usize];
                if !(span.free || face.free)
                    || face.corners.iter().any(|corner| span.ends.contains(corner))
                {
                    continue;
                }
                let corners = face.corners.map(|corner| points[corner]);
                let (floor, top) = bounds(corners);
                if floor.cmpgt(high).any() || top.cmplt(low).any() {
                    continue;
                }
                if crossing(p, q, corners) {
                    found.push((index as u32, at));
                }
            }
        }
        found
    }

    pub(crate) fn report(&self, asset: &ClothAsset, moving: f32) {
        println!(
            "\ncrossings (edges through faces)   at rest   own mean/worst/end   other sheets mean/worst/end   body mean/worst/end"
        );
        for (index, piece) in asset.pieces.iter().enumerate() {
            println!(
                "{:<30} {:>9}   {}    {}    {}",
                piece.name.chars().take(30).collect::<String>(),
                self.resting[index].total(),
                self.summary(index, moving, |count| count.own),
                self.summary(index, moving, |count| count.others),
                self.summary(index, moving, |count| count.body),
            );
        }
        let totals: Vec<u32> = self
            .samples
            .iter()
            .map(|(_, counts)| counts.iter().map(|count| count.total()).sum())
            .collect();
        let clean = totals.iter().filter(|total| **total == 0).count();
        println!(
            "all pieces: {:.1} crossings per frame, worst {}, {clean} of {} frames without any",
            totals.iter().map(|total| f64::from(*total)).sum::<f64>() / totals.len().max(1) as f64,
            totals.iter().copied().max().unwrap_or(0),
            totals.len(),
        );
        println!(
            "loose cloth: {:.2} crossings per frame, worst {}, {} of {} frames without any",
            self.loose.iter().sum::<u32>() as f32 / self.loose.len().max(1) as f32,
            self.loose.iter().copied().max().unwrap_or(0),
            self.loose.iter().filter(|loose| **loose == 0).count(),
            self.loose.len(),
        );
        println!(
            "against the body the cloth met: {} of {} frames without loose crossings, worst {}; the body fell behind {:.1} mm on average, {:.1} mm at most",
            self.met.iter().filter(|met| **met == 0).count(),
            self.met.len(),
            self.met.iter().copied().max().unwrap_or(0),
            1000.0 * self.lags.iter().sum::<f32>() / self.lags.len().max(1) as f32,
            1000.0 * self.lags.iter().copied().fold(0.0, f32::max),
        );
        self.describe_births(asset);
    }

    fn summary(&self, piece: usize, moving: f32, pick: fn(&Count) -> u32) -> String {
        let during: Vec<u32> = self
            .samples
            .iter()
            .filter(|(time, _)| *time <= moving)
            .map(|(_, counts)| pick(&counts[piece]))
            .collect();
        let mean = during.iter().sum::<u32>() as f32 / during.len().max(1) as f32;
        let worst = during.iter().copied().max().unwrap_or(0);
        let end = self
            .samples
            .last()
            .map_or(0, |(_, counts)| pick(&counts[piece]));
        format!("{mean:7.1} / {worst:4} / {end:4}")
    }
}

fn add(
    surface: Surface,
    triangles: impl Iterator<Item = [u32; 3]>,
    first: usize,
    free: impl Fn(usize) -> bool,
    spans: &mut Vec<Span>,
    faces: &mut Vec<Face>,
) {
    let mut edges = BTreeSet::new();
    for triangle in triangles {
        let corners = triangle.map(|corner| first + corner as usize);
        let [a, b, c] = corners;
        edges.extend([(a, b), (b, c), (c, a)].map(|(from, to)| (from.min(to), from.max(to))));
        faces.push(Face {
            surface,
            corners,
            free: corners.into_iter().any(&free),
        });
    }
    spans.extend(edges.into_iter().map(|(from, to)| Span {
        surface,
        ends: [from, to],
        free: free(from) || free(to),
    }));
}

fn bounds<const N: usize>(points: [Vec3; N]) -> (Vec3, Vec3) {
    points
        .into_iter()
        .fold((Vec3::MAX, Vec3::MIN), |(low, high), point| {
            (low.min(point), high.max(point))
        })
}

fn covered(low: Vec3, high: Vec3) -> impl Iterator<Item = IVec3> {
    let from = (low / CELL).floor().as_ivec3();
    let to = (high / CELL).floor().as_ivec3();
    (from.x..=to.x).flat_map(move |x| {
        (from.y..=to.y).flat_map(move |y| (from.z..=to.z).map(move |z| IVec3::new(x, y, z)))
    })
}

fn crossing(p: Vec3, q: Vec3, [a, b, c]: [Vec3; 3]) -> bool {
    let n = (b - a).cross(c - a);
    let (dp, dq) = ((p - a).dot(n), (q - a).dot(n));
    if dp * dq >= 0.0 {
        return false;
    }
    let hit = p + (q - p) * (dp / (dp - dq));
    [(a, b), (b, c), (c, a)]
        .iter()
        .all(|(from, to)| (*to - *from).cross(hit - *from).dot(n) > 0.0)
}
