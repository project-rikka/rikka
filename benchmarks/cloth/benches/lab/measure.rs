use std::collections::VecDeque;

use glam::Vec3;
use rikka_physics_tailor::{ClothAsset, EdgeKind, PieceKind};

use crate::RATE;
use crate::body::PosedBody;

const NYQUIST_GAIN: f32 = 4.0;
const OPPOSED: f32 = 0.5;
const VISIBLE_JITTER: f32 = 0.0003;
const SUNK: f32 = 0.001;
const WORKERS: usize = 16;

struct Member {
    piece: usize,
    free: bool,
}

struct Link {
    ends: [usize; 2],
    rest: f32,
    longest: f32,
    longest_at: f32,
}

#[derive(Clone, Copy, Default)]
struct Shake {
    total: f32,
    peak: f32,
    peak_at: f32,
    sunk: u32,
    deepest: f32,
}

struct Face {
    piece: usize,
    corners: [usize; 3],
}

pub(crate) struct Measure {
    members: Vec<Member>,
    faces: Vec<Face>,
    links: Vec<Link>,
    probes: Vec<Probe>,
    rest_clearance: Vec<f32>,
    rest_solid: Vec<f32>,
    shakes: Vec<Shake>,
    history: VecDeque<Vec<Vec3>>,
    carried_history: VecDeque<Vec<Vec3>>,
    previous: Option<Vec<Vec3>>,
    pub(crate) pieces: Vec<PieceTotals>,
    pub(crate) frames: Vec<FrameRecord>,
}

fn seams(members: &[Member], pieces: usize, points: &[Vec3]) -> Vec<Vec3> {
    let mut sums = vec![(Vec3::ZERO, 0.0f32); pieces];
    for (member, point) in members.iter().zip(points) {
        if !member.free {
            sums[member.piece].0 += *point;
            sums[member.piece].1 += 1.0;
        }
    }
    sums.into_iter()
        .map(|(sum, count)| sum / count.max(1.0))
        .collect()
}

#[derive(Clone, Copy)]
enum Probe {
    Particle(usize),
    Middle(usize, usize),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct PieceTotals {
    pub(crate) name: String,
    pub(crate) kind: Option<PieceKind>,
    pub(crate) particles: usize,
    pub(crate) jitter_sum: f64,
    pub(crate) jitter_worst: f32,
    pub(crate) visible: u64,
    pub(crate) observed: u64,
    pub(crate) sunk: u64,
    pub(crate) deepest: f32,
    pub(crate) longest: f32,
    pub(crate) away_sum: f64,
    pub(crate) away_most: f32,
    pub(crate) away_seen: u64,
    pub(crate) bobbing_sum: f64,
    pub(crate) swaying_sum: f64,
    pub(crate) swung: u64,
    pub(crate) turned: u64,
    pub(crate) turned_last: u32,
    pub(crate) faces: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FrameRecord {
    pub(crate) time: f32,
    pub(crate) jitter_mean: f32,
    pub(crate) jitter_worst: f32,
    pub(crate) visible: f32,
    pub(crate) carried_jitter: f32,
    pub(crate) sunk: u32,
    pub(crate) deepest: f32,
    pub(crate) in_solid: u32,
    pub(crate) longest: f32,
    pub(crate) shortest: f32,
    pub(crate) fastest: f32,
    pub(crate) away: f32,
    pub(crate) turned: u32,
}

impl Measure {
    pub(crate) fn new(asset: &ClothAsset, rest_body: &PosedBody) -> Measure {
        let mut members = Vec::new();
        let mut faces = Vec::new();
        let mut links = Vec::new();
        let mut probes = Vec::new();
        let mut rest = Vec::new();
        let mut pieces = Vec::new();
        for (index, piece) in asset.pieces.iter().enumerate() {
            let base = members.len();
            for particle in &piece.particles {
                if !particle.pinned {
                    probes.push(Probe::Particle(members.len()));
                }
                members.push(Member {
                    piece: index,
                    free: !particle.pinned,
                });
                rest.push(particle.rest);
            }
            if piece.kind == PieceKind::Sheet {
                faces.extend(piece.triangles.iter().map(|triangle| Face {
                    piece: index,
                    corners: triangle.map(|corner| base + corner as usize),
                }));
            }
            for edge in &piece.edges {
                if edge.kind != EdgeKind::Structural {
                    continue;
                }
                let ends = edge.ends.map(|end| base + end as usize);
                links.push(Link {
                    ends,
                    rest: edge.rest,
                    longest: 0.0,
                    longest_at: 0.0,
                });
                if piece.kind == PieceKind::Sheet && ends.iter().any(|&end| members[end].free) {
                    probes.push(Probe::Middle(ends[0], ends[1]));
                }
            }
            pieces.push(PieceTotals {
                name: piece.name.clone(),
                kind: Some(piece.kind),
                particles: piece.particles.len(),
                ..PieceTotals::default()
            });
        }
        let rest_clearance = clearances(&probes, &rest, rest_body)
            .into_iter()
            .map(|clearance| clearance.unwrap_or(f32::MAX).min(0.0))
            .collect();
        Measure {
            shakes: vec![Shake::default(); members.len()],
            rest_solid: rest
                .iter()
                .map(|point| rest_body.solid_distance(*point).min(0.0))
                .collect(),
            carried_history: VecDeque::new(),
            members,
            faces,
            links,
            probes,
            rest_clearance,
            history: VecDeque::new(),
            previous: None,
            pieces,
            frames: Vec::new(),
        }
    }

    pub(crate) fn observe(
        &mut self,
        time: f32,
        positions: &[Vec3],
        body: &PosedBody,
        targets: &[Vec3],
    ) -> Vec<Vec3> {
        let mut record = FrameRecord {
            time,
            shortest: 1.0,
            ..FrameRecord::default()
        };
        let mut sunk_points = Vec::new();
        for (probe, (clearance, rest)) in self.probes.iter().zip(
            clearances(&self.probes, positions, body)
                .into_iter()
                .zip(&self.rest_clearance),
        ) {
            let Some(clearance) = clearance else {
                continue;
            };
            let depth = rest - clearance;
            if depth <= SUNK {
                continue;
            }
            let (piece, point) = match *probe {
                Probe::Particle(at) => (self.members[at].piece, positions[at]),
                Probe::Middle(a, b) => (self.members[a].piece, 0.5 * (positions[a] + positions[b])),
            };
            record.sunk += 1;
            record.deepest = record.deepest.max(depth);
            let totals = &mut self.pieces[piece];
            totals.sunk += 1;
            totals.deepest = totals.deepest.max(depth);
            sunk_points.push(point);
            if let Probe::Particle(at) = *probe {
                self.shakes[at].sunk += 1;
                self.shakes[at].deepest = self.shakes[at].deepest.max(depth);
            }
        }
        for (at, member) in self.members.iter().enumerate() {
            if member.free && body.solid_distance(positions[at]) < self.rest_solid[at] - SUNK {
                record.in_solid += 1;
            }
        }
        let (mut away_sum, mut away_seen) = (0.0f64, 0u32);
        let hung = self.previous.as_ref().map(|previous| {
            (
                previous,
                seams(&self.members, self.pieces.len(), previous),
                seams(&self.members, self.pieces.len(), positions),
            )
        });
        for (at, member) in self.members.iter().enumerate() {
            if member.free {
                let away = positions[at].distance(targets[at]);
                away_sum += f64::from(away);
                away_seen += 1;
                let totals = &mut self.pieces[member.piece];
                totals.away_sum += f64::from(away);
                totals.away_most = totals.away_most.max(away);
                totals.away_seen += 1;
                if let Some((previous, then, now)) = &hung {
                    let swing = ((positions[at] - now[member.piece])
                        - (previous[at] - then[member.piece]))
                        * RATE;
                    totals.bobbing_sum += f64::from(swing.y.abs());
                    totals.swaying_sum += f64::from(swing.with_y(0.0).length());
                    totals.swung += 1;
                }
            }
        }
        for totals in &mut self.pieces {
            totals.turned_last = 0;
        }
        for face in &self.faces {
            let normal = |points: &[Vec3]| {
                let [a, b, c] = face.corners.map(|corner| points[corner]);
                (b - a).cross(c - a)
            };
            let totals = &mut self.pieces[face.piece];
            totals.faces += 1;
            if normal(positions).dot(normal(targets)) < 0.0 {
                totals.turned += 1;
                totals.turned_last += 1;
                record.turned += 1;
            }
        }
        record.away = (away_sum / f64::from(away_seen.max(1))) as f32;
        for link in &mut self.links {
            let length = positions[link.ends[0]].distance(positions[link.ends[1]]);
            let ratio = length / link.rest.max(1.0e-6);
            if ratio > link.longest {
                link.longest = ratio;
                link.longest_at = time;
            }
            record.longest = record.longest.max(ratio);
            record.shortest = record.shortest.min(ratio);
            let totals = &mut self.pieces[self.members[link.ends[0]].piece];
            totals.longest = totals.longest.max(ratio);
        }
        if let Some(previous) = &self.previous {
            record.fastest = positions
                .iter()
                .zip(previous)
                .zip(&self.members)
                .filter(|(_, member)| member.free)
                .map(|((now, then), _)| now.distance(*then) * RATE)
                .fold(0.0, f32::max);
        }
        if self.history.len() == 3 {
            let (mut sum, mut free, mut visible) = (0.0f64, 0u32, 0u32);
            let (mut carried_sum, mut carried) = (0.0f64, 0u32);
            for (at, member) in self.members.iter().enumerate() {
                let shaking = |history: &VecDeque<Vec<Vec3>>, now: Vec3| {
                    let earlier = history[0][at] - 2.0 * history[1][at] + history[2][at];
                    let later = history[1][at] - 2.0 * history[2][at] + now;
                    if earlier.dot(later) < -OPPOSED * earlier.length() * later.length() {
                        earlier.length().min(later.length()) / NYQUIST_GAIN
                    } else {
                        0.0
                    }
                };
                let world = shaking(&self.history, positions[at]);
                let jitter = if member.free {
                    world.min(shaking(&self.carried_history, positions[at] - targets[at]))
                } else {
                    world
                };
                if !member.free {
                    carried_sum += f64::from(jitter);
                    carried += 1;
                    continue;
                }
                sum += f64::from(jitter);
                free += 1;
                let shake = &mut self.shakes[at];
                shake.total += jitter;
                if jitter > shake.peak {
                    shake.peak = jitter;
                    shake.peak_at = time;
                }
                record.jitter_worst = record.jitter_worst.max(jitter);
                let totals = &mut self.pieces[member.piece];
                totals.jitter_sum += f64::from(jitter);
                totals.jitter_worst = totals.jitter_worst.max(jitter);
                totals.observed += 1;
                if jitter > VISIBLE_JITTER {
                    visible += 1;
                    totals.visible += 1;
                }
            }
            record.jitter_mean = (sum / f64::from(free.max(1))) as f32;
            record.visible = visible as f32 / free.max(1) as f32;
            record.carried_jitter = (carried_sum / f64::from(carried.max(1))) as f32;
            self.history.pop_front();
            self.carried_history.pop_front();
        }
        self.history.push_back(positions.to_vec());
        self.carried_history.push_back(
            positions
                .iter()
                .zip(targets)
                .map(|(position, target)| *position - *target)
                .collect(),
        );
        self.previous = Some(positions.to_vec());
        self.frames.push(record);
        sunk_points
    }
}

impl Measure {
    pub(crate) fn culprits(&self, asset: &ClothAsset, count: usize) {
        let mut locals = Vec::new();
        for piece in &asset.pieces {
            for (local, particle) in piece.particles.iter().enumerate() {
                locals.push((local, particle));
            }
        }
        let describe = |at: usize| {
            let (local, particle) = locals[at];
            format!(
                "{}#{local} depth {:.2} clear {:+.1}mm radius {:.1}mm mass {:.2e}{}",
                asset.pieces[self.members[at].piece].name,
                particle.depth,
                particle.clearance * 1000.0,
                particle.radius * 1000.0,
                particle.mass,
                if particle.pinned { " pinned" } else { "" },
            )
        };
        let mut links: Vec<&Link> = self.links.iter().collect();
        links.sort_by(|a, b| b.longest.total_cmp(&a.longest));
        println!("\nlongest edges");
        for link in links.into_iter().take(count) {
            println!(
                "  x{:.3} at {:.2}s rest {:.1}mm  [{}] - [{}]",
                link.longest,
                link.longest_at,
                link.rest * 1000.0,
                describe(link.ends[0]),
                describe(link.ends[1]),
            );
        }
        let mut order: Vec<usize> = (0..self.shakes.len()).collect();
        order.sort_by(|a, b| self.shakes[*b].total.total_cmp(&self.shakes[*a].total));
        println!("\nmost jitter");
        for at in order.iter().copied().take(count) {
            let shake = self.shakes[at];
            println!(
                "  total {:.1}mm peak {:.2}mm at {:.2}s  [{}]",
                shake.total * 1000.0,
                shake.peak * 1000.0,
                shake.peak_at,
                describe(at),
            );
        }
        order.sort_by(|a, b| {
            (self.shakes[*b].sunk, self.shakes[*b].deepest)
                .partial_cmp(&(self.shakes[*a].sunk, self.shakes[*a].deepest))
                .expect("finite depths")
        });
        println!("\nmost sunk");
        for at in order.iter().copied().take(count) {
            let shake = self.shakes[at];
            println!(
                "  {} frames deepest {:.1}mm  [{}]",
                shake.sunk,
                shake.deepest * 1000.0,
                describe(at),
            );
        }
    }
}

fn clearances(probes: &[Probe], positions: &[Vec3], body: &PosedBody) -> Vec<Option<f32>> {
    let chunk = probes.len().div_ceil(WORKERS).max(1);
    let mut clearances = vec![None; probes.len()];
    std::thread::scope(|scope| {
        for (probes, clearances) in probes.chunks(chunk).zip(clearances.chunks_mut(chunk)) {
            scope.spawn(move || {
                for (probe, clearance) in probes.iter().zip(clearances) {
                    let point = match *probe {
                        Probe::Particle(at) => positions[at],
                        Probe::Middle(a, b) => 0.5 * (positions[a] + positions[b]),
                    };
                    *clearance = body.signed_distance(point);
                }
            });
        }
    });
    clearances
}
