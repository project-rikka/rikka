use glam::Vec3;
use rikka_gpu::Batch;
use rikka_physics_gpu::Pass;

use crate::cloth::Cloth;
use crate::figure::{BOUNDARIES, Figure, FigureId, FrameLayout, VEC4};
use crate::gpu::Variant;
use crate::grid::CELLS;
use crate::guard::Guarded;
use crate::launch::{NARROW_WIDTH, PROBE_LANES, WIDTH};
use crate::layout::{FigureRecord, JobRecord};
use crate::step::jobs::Context;
use crate::step::{JOB_BYTES, StepPlan, TABLE_BYTES};

pub(crate) struct Environment {
    pub(crate) time: f32,
    pub(crate) wind: Vec3,
    pub(crate) turbulence: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Substep {
    pub(crate) index: u32,
    pub(crate) count: u32,
}

struct Solve {
    variant: Variant,
    figure: FigureId,
    job: JobRecord,
}

struct Launches {
    table: u64,
    jobs: u64,
    first_solve: u32,
    solves: Vec<Solve>,
}

impl Cloth {
    pub(crate) fn record(
        &self,
        batch: &mut Batch,
        round: &[StepPlan],
        environment: &Environment,
        measured: bool,
        cursors: &mut (u64, u64),
    ) {
        if round.is_empty() {
            return;
        }
        if let Some(tracer) = &self.tracer {
            tracer.begin_round();
        }
        let substeps = round
            .iter()
            .map(|step_plan| step_plan.substeps)
            .max()
            .unwrap_or(1);
        let figures: Vec<&Figure> = round
            .iter()
            .map(|step_plan| &self.figures[&step_plan.figure])
            .collect();
        for (step_plan, figure) in round.iter().zip(&figures) {
            batch.write(&figure.frame, 0, &framed(figure.frame_layout, step_plan));
        }
        let table = cursors.1;
        let records: Vec<FigureRecord> = figures
            .iter()
            .map(|figure| self.table_record(figure))
            .collect();
        batch.write(&self.tables, table, bytemuck::cast_slice(&records));
        cursors.1 += records.len() as u64 * TABLE_BYTES;
        let context = |index: usize| Context {
            environment,
            table: self.tables.address() + table,
            index: index as u32,
            substeps,
        };
        let planned = || round.iter().zip(&figures).enumerate();
        let mut jobs: Vec<JobRecord> = planned()
            .map(|(index, (step_plan, figure))| self.probe_job(figure, step_plan, &context(index)))
            .collect();
        let mut solves = Vec::new();
        for (index, (step_plan, figure)) in planned() {
            for group in &figure.topology.groups {
                solves.push(Solve {
                    variant: self.solvers.variant(group.particles.count),
                    figure: step_plan.figure,
                    job: self.solve_job(figure, step_plan, group, &context(index)),
                });
            }
        }
        solves.sort_by_key(|solve| solve.variant);
        let first_solve = jobs.len() as u32;
        jobs.extend(solves.iter().map(|solve| solve.job));
        let launches = Launches {
            table,
            jobs: cursors.0,
            first_solve,
            solves,
        };
        batch.write(&self.jobs, launches.jobs, bytemuck::cast_slice(&jobs));
        cursors.0 += jobs.len() as u64 * JOB_BYTES;
        for figure in &figures {
            keep_state(batch, figure, figure.posed_layout.step_start);
        }
        self.tap(batch, "start", None, &figures);
        self.skin(batch, &figures, BOUNDARIES);
        for (step_plan, figure) in round.iter().zip(&figures) {
            if step_plan.fresh && figure.body_vertices() > 0 {
                batch.copy_buffer(
                    &figure.posed,
                    figure.body_offset(0),
                    &figure.state,
                    figure.state_layout.held,
                    u64::from(figure.body_vertices()) * VEC4,
                );
            }
        }
        let guarded = Guarded::together(round, &figures);
        self.tap(batch, "skin", None, &figures);
        self.collide(batch, &figures, &launches);
        for index in 0..substeps {
            let substep = Substep {
                index,
                count: substeps,
            };
            for figure in &figures {
                keep_state(batch, figure, figure.posed_layout.substep_start);
            }
            self.solve(batch, &figures, &launches, substep);
            self.tap(batch, "solve", Some(index), &figures);
            let measured = measured && index + 1 == substeps;
            self.guard(batch, &guarded, substep, measured);
            self.tap(batch, "guard", Some(index), &figures);
        }
    }

    fn collide(&self, batch: &mut Batch, figures: &[&Figure], launches: &Launches) {
        self.grid.clear(batch, CELLS);
        let obstacles: u32 = figures
            .iter()
            .map(|figure| figure.body_triangles() + figure.topology.triangles.len() as u32)
            .sum();
        for placing in [0u32, 1] {
            if placing == 1 {
                self.grid.scan(batch, &self.scan, CELLS);
            }
            let mut pass = Pass::direct(&self.kernels.obstacles, obstacles, WIDTH)
                .read_at(&self.tables, launches.table)
                .write(&self.grid.cells)
                .write(&self.grid.items)
                .write(&self.grid.spheres)
                .write(&self.grid.large)
                .uint(figures.len() as u32)
                .uint(placing)
                .float(self.settings.step_span());
            for figure in figures {
                pass = pass
                    .reads_through(&figure.posed)
                    .reads_through(&figure.state)
                    .reads_through(&figure.statics)
                    .reads_through(&figure.frame);
            }
            pass.run(batch);
        }
        self.tap_grid(batch);
        for (index, figure) in figures.iter().enumerate() {
            let mut pass = Pass::direct(
                &self.kernels.probe,
                figure.count() * PROBE_LANES,
                NARROW_WIDTH,
            )
            .read_at(&self.jobs, launches.jobs)
            .uint(index as u32)
            .reads_through(&self.tables)
            .reads_through(&self.grid.cells)
            .reads_through(&self.grid.items)
            .reads_through(&self.grid.spheres)
            .reads_through(&self.grid.large)
            .writes_through(&figure.contacts)
            .writes_through(&figure.scratch)
            .reads_through(&figure.state)
            .reads_through(&figure.frame)
            .reads_through(&figure.normals);
            for other in figures {
                pass = pass
                    .reads_through(&other.posed)
                    .reads_through(&other.state)
                    .reads_through(&other.statics);
            }
            pass.run(batch);
        }
        self.tap(batch, "probe", None, figures);
    }

    fn solve(&self, batch: &mut Batch, figures: &[&Figure], launches: &Launches, substep: Substep) {
        let solves = &launches.solves;
        let mut start = 0;
        while start < solves.len() {
            let variant = solves[start].variant;
            let end = start
                + solves[start..]
                    .iter()
                    .take_while(|solve| solve.variant == variant)
                    .count();
            let mut pass = Pass::direct(self.solvers.kernel(variant), (end - start) as u32, 1)
                .read_at(&self.jobs, launches.jobs)
                .uint(launches.first_solve + start as u32)
                .uint(substep.index)
                .reads_through(&self.tables);
            let mut visited: Vec<FigureId> = Vec::new();
            for solve in &solves[start..end] {
                if visited.contains(&solve.figure) {
                    continue;
                }
                visited.push(solve.figure);
                let figure = &self.figures[&solve.figure];
                pass = pass
                    .reads_through(&figure.frame)
                    .reads_through(&figure.normals)
                    .writes_through(&figure.state)
                    .writes_through(&figure.contacts)
                    .writes_through(&figure.scratch);
            }
            for other in figures {
                pass = pass
                    .reads_through(&other.frame)
                    .reads_through(&other.posed)
                    .reads_through(&other.statics);
            }
            pass.run(batch);
            start = end;
        }
    }
}

fn keep_state(batch: &mut Batch, figure: &Figure, at: u64) {
    batch.copy_buffer(
        &figure.state,
        0,
        &figure.posed,
        at,
        2 * u64::from(figure.count()) * VEC4,
    );
}

fn framed(layout: FrameLayout, step_plan: &StepPlan) -> Vec<u8> {
    let mut bytes = vec![0; layout.step_plan as usize];
    for (at, section) in [
        (layout.palettes, bytemuck::cast_slice(&step_plan.palettes)),
        (layout.pieces, bytemuck::cast_slice(&step_plan.pieces)),
        (layout.colliders, bytemuck::cast_slice(&step_plan.colliders)),
        (layout.planes, bytemuck::cast_slice(&step_plan.planes)),
        (layout.grabs, bytemuck::cast_slice(&step_plan.grabs)),
    ] {
        let at = at as usize;
        bytes[at..at + section.len()].copy_from_slice(section);
    }
    bytes
}
