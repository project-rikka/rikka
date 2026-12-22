use glam::{Vec3, Vec4};
use rikka_gpu::{Batch, Compute, ComputeBuffer, Download};
use rikka_physics_gpu::Pass;
use rikka_physics_tailor::MAX_GRABS;

use crate::cloth::Cloth;
use crate::error::Result;
use crate::figure::{Figure, VEC4};
use crate::grid::CELLS;
use crate::launch::{NARROW_WIDTH, WIDTH};
use crate::layout::{JUDGED_PER_GROUP, PUSH_WORDS, SurfaceRecord, TANGLE_WORDS};
use crate::readback::STATS_WORDS;
use crate::step::{MAX_FIGURES, StepPlan, Substep};

const WORD: u64 = 4;
const PAIRS_PER_PARTICLE: u64 = 384;
const FEWEST_PAIRS: u64 = 65_536;
const FEWEST_VERTICES: u64 = 256;
const COUNT_WORDS: u64 = 5;
const GROUPS_OFFSET: u64 = WORD;
const MOST_PAIRS_OFFSET: u64 = 4 * WORD;
const COARSE_CELLS: u64 = CELLS / 3 * 2;
const PASSES: u32 = 6;
const APART: f32 = 1.5;
const NO_GROUND: f32 = -1.0e30;
const CROWDED: f32 = 0.75;
const QUERIES: [Query; 4] = [
    Query {
        label: "cloth vertices",
        lanes: 16,
        once: false,
    },
    Query {
        label: "cloth edges",
        lanes: 8,
        once: false,
    },
    Query {
        label: "body vertices",
        lanes: 2,
        once: false,
    },
    Query {
        label: "body edges",
        lanes: 2,
        once: true,
    },
];
const SURFACE_BYTES: u64 = size_of::<SurfaceRecord>() as u64;

struct Query {
    label: &'static str,
    lanes: u32,
    once: bool,
}

pub(crate) struct Guard {
    surfaces: ComputeBuffer,
    hands: ComputeBuffer,
    vertices: Vertices,
    faces: ComputeBuffer,
    pairs: ComputeBuffer,
    gaps: ComputeBuffer,
    count: ComputeBuffer,
}

#[derive(Clone, Copy)]
struct Carry {
    pivot: Vec3,
    shift: Vec3,
    axis: Vec3,
    angle: f32,
}

impl Carry {
    const NONE: Carry = Carry {
        pivot: Vec3::ZERO,
        shift: Vec3::ZERO,
        axis: Vec3::Y,
        angle: 0.0,
    };

    fn of(figure: &Figure, step_plan: &StepPlan) -> Carry {
        let piece = &step_plan.pieces[figure.topology.carrier];
        Carry {
            pivot: Vec3::from_slice(&piece.centre),
            shift: Vec3::from_slice(&piece.felt) + Vec3::from_slice(&piece.carried),
            axis: Vec3::from_slice(&piece.turn),
            angle: piece.turn[3],
        }
    }

    fn during(self, substep: Substep) -> Carry {
        let share = 1.0 / substep.count as f32;
        Carry {
            pivot: self.pivot + self.shift * (share * substep.index as f32),
            shift: self.shift * share,
            axis: self.axis,
            angle: self.angle * share,
        }
    }
}

pub(crate) struct Guarded<'a> {
    figures: Vec<(&'a Figure, Carry)>,
    grips: Vec<[f32; 2]>,
    hands: Vec<[Vec4; 2]>,
}

impl<'a> Guarded<'a> {
    pub(crate) fn together(round: &[StepPlan], figures: &[&'a Figure]) -> Guarded<'a> {
        let carries: Vec<Carry> = round
            .iter()
            .zip(figures)
            .map(|(step_plan, figure)| Carry::of(figure, step_plan))
            .collect();
        let alone = |at: usize| {
            carries
                .iter()
                .zip(figures)
                .enumerate()
                .all(|(other, (carry, figure))| {
                    other == at
                        || carry.pivot.distance(carries[at].pivot)
                            > APART * (figure.topology.extent + figures[at].topology.extent)
                })
        };
        Guarded {
            grips: round.iter().map(|step_plan| step_plan.grips).collect(),
            hands: round
                .iter()
                .flat_map(|step_plan| {
                    let (from, to) = step_plan.grabs.split_at(MAX_GRABS);
                    from.iter().zip(to)
                })
                .map(|(from, to)| [Vec4::from_array(*from), Vec4::from_array(*to)])
                .filter(|[_, to]| to.w > 0.0)
                .collect(),
            figures: figures
                .iter()
                .enumerate()
                .map(|(at, figure)| (*figure, if alone(at) { carries[at] } else { Carry::NONE }))
                .collect(),
        }
    }

    fn over<'p>(&self, pass: Pass<'p>) -> Pass<'p> {
        self.figures.iter().fold(pass, |pass, (figure, _)| {
            pass.reads_through(&figure.statics)
                .reads_through(&figure.frame)
                .reads_through(&figure.state)
                .reads_through(&figure.scratch)
                .reads_through(&figure.posed)
                .reads_through(&figure.contacts)
                .reads_through(&figure.normals)
        })
    }
}

struct Vertices {
    now: ComputeBuffer,
    goal: ComputeBuffer,
    tangles: ComputeBuffer,
    cuts: ComputeBuffer,
    pushes: ComputeBuffer,
}

impl Vertices {
    fn new(compute: &Compute, count: u64) -> Result<Vertices> {
        let vertices = Vertices {
            now: compute.buffer(count * VEC4)?,
            goal: compute.buffer(count * VEC4)?,
            tangles: compute.buffer(count * TANGLE_WORDS * WORD)?,
            cuts: compute.buffer(count * WORD)?,
            pushes: compute.buffer(count * PUSH_WORDS * WORD)?,
        };
        let mut batch = compute.batch();
        batch.fill(&vertices.cuts, 0);
        batch.fill(&vertices.pushes, 0);
        batch.submit()?;
        Ok(vertices)
    }

    fn capacity(&self) -> u64 {
        self.cuts.size() / WORD
    }
}

impl Guard {
    pub(crate) fn new(compute: &Compute) -> Result<Guard> {
        Ok(Guard {
            surfaces: compute.buffer(MAX_FIGURES as u64 * SURFACE_BYTES)?,
            hands: compute.buffer((MAX_FIGURES * MAX_GRABS) as u64 * VEC4)?,
            vertices: Vertices::new(compute, FEWEST_VERTICES)?,
            faces: compute.buffer(FEWEST_VERTICES * VEC4)?,
            pairs: compute.buffer(FEWEST_PAIRS * VEC4)?,
            gaps: compute.buffer(FEWEST_PAIRS * WORD)?,
            count: compute.buffer(COUNT_WORDS * WORD)?,
        })
    }

    pub(crate) fn reserve(
        &mut self,
        compute: &Compute,
        figures: &[&Figure],
        met: u32,
    ) -> Result<()> {
        let vertices: u64 = figures
            .iter()
            .map(|figure| u64::from(figure.count() + figure.body_vertices()))
            .sum();
        if vertices > self.vertices.capacity() {
            self.vertices = Vertices::new(compute, vertices.next_power_of_two())?;
        }
        let faces: u64 = figures
            .iter()
            .map(|figure| {
                figure.topology.triangles.len() as u64 + u64::from(figure.body_triangles())
            })
            .sum();
        if faces * VEC4 > self.faces.size() {
            self.faces = compute.buffer((faces * VEC4).next_power_of_two())?;
        }
        let particles: u64 = figures.iter().map(|figure| u64::from(figure.count())).sum();
        let pairs = (particles * PAIRS_PER_PARTICLE)
            .max(FEWEST_PAIRS)
            .max((met as f32 / CROWDED) as u64)
            .next_power_of_two()
            .min(u64::from(compute.widest_launch()) * JUDGED_PER_GROUP);
        if pairs > self.capacity() {
            self.pairs = compute.buffer(pairs * VEC4)?;
            self.gaps = compute.buffer(pairs * WORD)?;
        }
        Ok(())
    }

    pub(crate) fn begin(&self, batch: &mut Batch) {
        batch.fill(&self.count, 0);
    }

    pub(crate) fn download_most_pairs(&self, batch: &mut Batch) -> Download {
        batch.download_range(&self.count, MOST_PAIRS_OFFSET, WORD)
    }

    fn capacity(&self) -> u64 {
        self.gaps.size() / WORD
    }
}

impl Cloth {
    pub(crate) fn guard(
        &self,
        batch: &mut Batch,
        guarded: &Guarded<'_>,
        substep: Substep,
        measured: bool,
    ) {
        let guard = &self.guard;
        let kernels = &self.kernels;
        let moving = &guard.vertices;
        let capacity = guard.capacity() as u32;
        let mut records = Vec::with_capacity(guarded.figures.len());
        let mut vertices = 0;
        let mut obstacles = 0;
        let mut queries = [0; QUERIES.len()];
        for ((figure, carry), grips) in guarded.figures.iter().zip(&guarded.grips) {
            let record = SurfaceRecord {
                grips: [grips[0], grips[1], 0.0, 0.0],
                fastest: self.stats.address() + records.len() as u64 * STATS_WORDS * WORD,
                ..surface_record(figure, vertices, carry.during(substep), substep)
            };
            vertices += figure.count() + figure.body_vertices();
            obstacles += record.counts[1] + record.counts[3];
            let asked = [
                record.counts[0],
                record.bases[1],
                record.counts[2],
                record.bases[2],
            ];
            for (total, asked) in queries.iter_mut().zip(asked) {
                *total += asked;
            }
            records.push(record);
        }
        let listed = records.len() as u32;
        batch.write(&guard.surfaces, 0, bytemuck::cast_slice(&records));
        let through = (substep.index + 1) as f32 / substep.count as f32;
        let hands: Vec<[f32; 4]> = guarded
            .hands
            .iter()
            .map(|[from, to]| from.lerp(*to, through).to_array())
            .collect();
        if !hands.is_empty() {
            batch.write(&guard.hands, 0, bytemuck::cast_slice(&hands));
        }
        batch.fill_range(&guard.count, 0, WORD, 0);
        if substep.index == 0 {
            let tangles = u64::from(vertices) * TANGLE_WORDS * WORD;
            batch.fill_range(&moving.tangles, 0, tangles, 0);
        }
        guarded
            .over(
                Pass::direct(&kernels.guard_gather, vertices, WIDTH)
                    .read(&guard.surfaces)
                    .write(&moving.now)
                    .write(&moving.goal)
                    .write(&moving.tangles)
                    .read(&guard.hands)
                    .uint(listed)
                    .uint(hands.len() as u32),
            )
            .run(batch);
        self.grid.clear(batch, COARSE_CELLS);
        for placing in [0u32, 1] {
            if placing == 1 {
                self.grid.scan(batch, &self.scan, COARSE_CELLS);
            }
            guarded
                .over(
                    Pass::direct(&kernels.guard_grid, obstacles, WIDTH)
                        .read(&guard.surfaces)
                        .read(&moving.now)
                        .read(&moving.goal)
                        .write(&guard.faces)
                        .write(&self.grid.cells)
                        .write(&self.grid.items)
                        .write(&self.grid.spheres)
                        .write(&self.grid.large)
                        .uint(listed)
                        .uint(placing),
                )
                .run(batch);
        }
        for (kind, (query, asked)) in QUERIES.iter().zip(queries).enumerate() {
            if query.once && substep.index > 0 {
                continue;
            }
            guarded
                .over(
                    Pass::direct(&kernels.guard_pairs, asked * query.lanes, NARROW_WIDTH)
                        .label(query.label)
                        .read(&guard.surfaces)
                        .read(&moving.now)
                        .read(&moving.goal)
                        .write(&moving.tangles)
                        .read(&guard.faces)
                        .read(&self.grid.cells)
                        .read(&self.grid.items)
                        .read(&self.grid.spheres)
                        .read(&self.grid.large)
                        .write(&guard.pairs)
                        .write(&guard.gaps)
                        .write(&guard.count)
                        .uint(listed)
                        .uint(capacity)
                        .uint(kind as u32)
                        .uint(query.lanes),
                )
                .run(batch);
        }
        Pass::direct(&kernels.guard_size, 1, 1)
            .write(&guard.count)
            .uint(capacity)
            .run(batch);
        for _ in 0..PASSES {
            Pass::indirect(&kernels.guard_judge, &guard.count, GROUPS_OFFSET)
                .read(&moving.now)
                .read(&moving.goal)
                .read(&moving.tangles)
                .write(&moving.cuts)
                .write(&moving.pushes)
                .read(&guard.pairs)
                .read(&guard.gaps)
                .read(&guard.count)
                .run(batch);
            Pass::direct(&kernels.guard_advance, vertices, WIDTH)
                .write(&moving.now)
                .write(&moving.goal)
                .write(&moving.cuts)
                .write(&moving.pushes)
                .read(&guard.count)
                .uint(vertices)
                .uint(capacity)
                .float(self.settings.floor.unwrap_or(NO_GROUND))
                .run(batch);
        }
        let mut scatter = guarded.over(
            Pass::direct(&kernels.guard_scatter, vertices, WIDTH)
                .read(&guard.surfaces)
                .read(&moving.now)
                .read(&moving.goal)
                .uint(listed)
                .float(self.settings.step_span() / substep.count as f32)
                .float(if measured {
                    self.settings.step_span()
                } else {
                    0.0
                }),
        );
        for (figure, _) in &guarded.figures {
            scatter = scatter.writes_through(&figure.state);
        }
        if measured {
            scatter = scatter.writes_through(&self.stats);
        }
        scatter.run(batch);
    }
}

fn surface_record(figure: &Figure, first: u32, carry: Carry, substep: Substep) -> SurfaceRecord {
    let sections = figure.sections;
    let scratch = figure.scratch_layout;
    let through = |at: u32| at as f32 / substep.count as f32;
    SurfaceRecord {
        triangles: figure.statics_at(sections.triangles),
        body_triangles: figure.statics_at(sections.body_triangles),
        edges: figure.statics_at(sections.edges),
        body_edges: figure.statics_at(sections.body_edges),
        borders: figure.statics_at(sections.borders),
        rest: figure.statics_at(sections.rest),
        body_rest: figure.statics_at(sections.body_rest),
        traits: figure.statics_at(sections.traits),
        starts: figure.scratch_at(scratch.starts),
        aims: figure.scratch_at(scratch.aims),
        positions: figure.state.address(),
        velocities: figure.state.address() + figure.velocities(),
        held: figure.held_body(),
        posed_from: figure.body_at(0),
        posed_to: figure.body_at(1),
        contacts: figure.contacts.address(),
        geometry: figure.scratch_at(scratch.geometry),
        pieces: figure.frame.address() + figure.frame_layout.pieces,
        step_start: figure.posed_at(figure.posed_layout.step_start),
        fastest: 0,
        normals: figure.normals.address(),
        padding: 0,
        grips: [0.0; 4],
        counts: [
            figure.count(),
            figure.topology.triangles.len() as u32,
            figure.body_vertices(),
            figure.body_triangles(),
        ],
        bases: [
            first,
            figure.topology.borders.edges.len() as u32,
            figure.topology.body_borders.edges.len() as u32,
            figure.topology.surface_edges as u32,
        ],
        pivot: carry.pivot.extend(through(substep.index)).to_array(),
        shift: carry.shift.extend(through(substep.index + 1)).to_array(),
        turn: carry.axis.extend(carry.angle).to_array(),
    }
}
