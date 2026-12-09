use glam::Vec3;
use rikka_physics_tailor::{ClothAsset, PieceKind};

const ADJOINING: f32 = 1.5;

struct Span {
    piece: usize,
    ends: [usize; 2],
    near: f32,
}

struct Face {
    piece: usize,
    corners: [usize; 3],
}

#[derive(Clone, Copy, Default)]
struct Count {
    own: u32,
    others: u32,
}

pub(crate) struct Tangle {
    spans: Vec<Span>,
    faces: Vec<Face>,
    rest: Vec<Vec3>,
    samples: Vec<(f32, Vec<Count>)>,
}

impl Tangle {
    pub(crate) fn new(asset: &ClothAsset) -> Tangle {
        let mut tangle = Tangle {
            spans: Vec::new(),
            faces: Vec::new(),
            rest: Vec::new(),
            samples: Vec::new(),
        };
        let mut first = 0;
        for (piece, described) in asset.pieces.iter().enumerate() {
            tangle
                .rest
                .extend(described.particles.iter().map(|particle| particle.rest));
            if described.kind == PieceKind::Sheet {
                tangle.spans.extend(described.edges.iter().map(|edge| Span {
                    piece,
                    ends: edge.ends.map(|end| first + end as usize),
                    near: ADJOINING * edge.rest,
                }));
                tangle
                    .faces
                    .extend(described.triangles.iter().map(|corners| Face {
                        piece,
                        corners: corners.map(|corner| first + corner as usize),
                    }));
            }
            first += described.particles.len();
        }
        tangle
    }

    pub(crate) fn observe(&mut self, time: f32, pieces: usize, positions: &[Vec3]) {
        let mut counts = vec![Count::default(); pieces];
        for span in &self.spans {
            let [p, q] = span.ends.map(|end| positions[end]);
            let (low, high) = (p.min(q), p.max(q));
            for face in &self.faces {
                let [a, b, c] = face.corners.map(|corner| positions[corner]);
                if a.min(b).min(c).cmpgt(high).any() || a.max(b).max(c).cmplt(low).any() {
                    continue;
                }
                let own = face.piece == span.piece;
                let adjoining = own
                    && face.corners.iter().any(|&corner| {
                        span.ends
                            .iter()
                            .any(|&end| self.rest[corner].distance(self.rest[end]) < span.near)
                    });
                if adjoining || !crossing(p, q, [a, b, c]) {
                    continue;
                }
                if own {
                    counts[span.piece].own += 1;
                } else {
                    counts[span.piece].others += 1;
                }
            }
        }
        self.samples.push((time, counts));
    }

    pub(crate) fn report(&self, asset: &ClothAsset, moving: f32) {
        println!(
            "\ntangle (edges through sheets)     own mean/worst/end   other sheets mean/worst/end"
        );
        for (piece, described) in asset.pieces.iter().enumerate() {
            if described.kind != PieceKind::Sheet {
                continue;
            }
            let summary = |pick: fn(&Count) -> u32| {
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
            };
            println!(
                "{:<26} {}    {}",
                described.name,
                summary(|count| count.own),
                summary(|count| count.others)
            );
        }
    }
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
