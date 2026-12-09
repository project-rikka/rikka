use glam::Vec3;

use crate::asset::{Piece, PieceKind};

const DOWN: Vec3 = Vec3::NEG_Y;
const ROUNDS: usize = 800;

struct Cable {
    ends: [usize; 2],
    along: Vec3,
    step: f32,
}

struct Net {
    cables: Vec<Cable>,
    weights: Vec<Vec3>,
    mass: Vec<f32>,
    free: Vec<bool>,
}

impl Net {
    fn unheld(&self, tensions: &[f32], mut unheld: Vec<Vec3>) -> Vec<Vec3> {
        unheld.clone_from(&self.weights);
        for (cable, tension) in self.cables.iter().zip(tensions) {
            let [a, b] = cable.ends;
            unheld[a] += cable.along * *tension;
            unheld[b] -= cable.along * *tension;
        }
        unheld
    }

    fn slope(&self, cable: &Cable, unheld: &[Vec3]) -> f32 {
        let [a, b] = cable.ends;
        let pulled = |end: usize| {
            if self.free[end] {
                unheld[end].dot(cable.along) / self.mass[end]
            } else {
                0.0
            }
        };
        pulled(a) - pulled(b)
    }

    fn tensions(&self) -> Vec<f32> {
        let mut tensions = vec![0.0f32; self.cables.len()];
        let mut ahead = tensions.clone();
        let mut stepped = tensions.clone();
        let mut unheld = Vec::new();
        let mut momentum = 1.0f32;
        for _ in 0..ROUNDS {
            unheld = self.unheld(&ahead, unheld);
            for ((stepped, cable), tension) in stepped.iter_mut().zip(&self.cables).zip(&ahead) {
                *stepped = (tension - self.slope(cable, &unheld) * cable.step).max(0.0);
            }
            let overshot: f32 = (0..stepped.len())
                .map(|at| (ahead[at] - stepped[at]) * (stepped[at] - tensions[at]))
                .sum();
            let grown = 0.5 * (1.0 + (1.0 + 4.0 * momentum * momentum).sqrt());
            let (carried, next) = if overshot > 0.0 {
                (0.0, 1.0)
            } else {
                ((momentum - 1.0) / grown, grown)
            };
            for at in 0..stepped.len() {
                ahead[at] = stepped[at] + carried * (stepped[at] - tensions[at]);
            }
            std::mem::swap(&mut tensions, &mut stepped);
            momentum = next;
        }
        tensions
    }
}

pub(crate) fn supports(piece: &Piece) -> Vec<Vec3> {
    let count = piece.particles.len();
    let mut carrier: Vec<usize> = (0..count).collect();
    if piece.kind == PieceKind::Strands {
        for node in &piece.strand_nodes {
            carrier[node.side as usize] = node.origin as usize;
        }
    }
    let mut mass = vec![0.0f32; count];
    for (at, particle) in piece.particles.iter().enumerate() {
        mass[carrier[at]] += particle.mass;
    }
    let free: Vec<bool> = (0..count)
        .map(|at| carrier[at] == at && !piece.particles[at].pinned)
        .collect();
    let mut cabled = vec![0u32; count];
    let links = piece.edges.iter().map(|edge| edge.ends);
    let tethers = piece
        .tethers
        .iter()
        .map(|tether| [tether.particle, tether.anchor]);
    let spans: Vec<([usize; 2], Vec3)> = links
        .chain(tethers)
        .filter_map(|ends| {
            let ends = ends.map(|end| end as usize);
            let [a, b] = ends;
            let carried = carrier[a] == a && carrier[b] == b;
            let along = (piece.particles[b].rest - piece.particles[a].rest).try_normalize()?;
            (carried && (free[a] || free[b])).then_some((ends, along))
        })
        .collect();
    for (ends, _) in &spans {
        for end in ends {
            cabled[*end] += 1;
        }
    }
    let busiest = (0..count)
        .filter(|at| free[*at])
        .map(|at| cabled[at])
        .max()
        .unwrap_or(0)
        .max(1) as f32;
    let net = Net {
        cables: spans
            .into_iter()
            .map(|(ends, along)| {
                let give: f32 = ends
                    .iter()
                    .filter(|end| free[**end])
                    .map(|end| 1.0 / mass[*end])
                    .sum();
                Cable {
                    ends,
                    along,
                    step: 1.0 / (busiest * give),
                }
            })
            .collect(),
        weights: mass.iter().map(|mass| DOWN * *mass).collect(),
        mass,
        free,
    };
    let unheld = net.unheld(&net.tensions(), Vec::new());
    (0..count)
        .map(|at| {
            let node = carrier[at];
            if net.free[node] {
                -unheld[node] / net.mass[node]
            } else {
                Vec3::ZERO
            }
        })
        .collect()
}
