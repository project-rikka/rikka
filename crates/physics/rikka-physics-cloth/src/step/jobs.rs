use crate::cloth::Cloth;
use crate::figure::Figure;
use crate::layout::{FigureRecord, Group, JobRecord};
use crate::step::StepPlan;
use crate::step::round::Environment;

pub(crate) struct Context<'a> {
    pub(crate) environment: &'a Environment,
    pub(crate) table: u64,
    pub(crate) index: u32,
    pub(crate) substeps: u32,
}

impl Cloth {
    pub(crate) fn table_record(&self, figure: &Figure) -> FigureRecord {
        let sections = figure.sections;
        let posed = figure.posed_layout;
        FigureRecord {
            positions: figure.state.address(),
            step_start: figure.posed_at(posed.step_start),
            rest: figure.statics_at(sections.rest),
            traits: figure.statics_at(sections.traits),
            triangles: figure.statics_at(sections.triangles),
            pieces: figure.frame.address() + figure.frame_layout.pieces,
            body_from: figure.held_body(),
            body_to: figure.body_at(1),
            body_triangles: figure.statics_at(sections.body_triangles),
            incident_starts: figure.statics_at(sections.incident_starts),
            incident: figure.statics_at(sections.incident),
            step_motion: figure.posed_at(posed.step_motion),
            substep_start: figure.posed_at(posed.substep_start),
            substep_motion: figure.posed_at(posed.substep_motion),
            counts: [
                figure.count(),
                figure.topology.triangles.len() as u32,
                figure.body_vertices(),
                figure.body_triangles(),
            ],
        }
    }

    pub(crate) fn probe_job(
        &self,
        figure: &Figure,
        step_plan: &StepPlan,
        context: &Context<'_>,
    ) -> JobRecord {
        let sections = figure.sections;
        let scratch = figure.scratch_layout;
        let state = figure.state_layout;
        let posed = figure.posed_layout;
        let floor = self.settings.floor;
        let h = 1.0 / (self.settings.rate * context.substeps as f32);
        let environment = context.environment;
        JobRecord {
            positions: figure.state.address(),
            velocities: figure.state.address() + state.velocities,
            turns: figure.state.address() + state.turns,
            starts: figure.scratch_at(scratch.starts),
            preds: figure.scratch_at(scratch.preds),
            planes: figure.scratch_at(scratch.planes),
            goals: figure.scratch_at(scratch.goals),
            aims: figure.scratch_at(scratch.aims),
            step_start: figure.posed_at(posed.step_start),
            targets_from: figure.targets_at(0),
            targets_to: figure.targets_at(1),
            rest: figure.statics_at(sections.rest),
            traits: figure.statics_at(sections.traits),
            trait_vecs: figure.statics_at(sections.traits),
            offsets: figure.statics_at(sections.offsets),
            links: figure.statics_at(sections.links),
            bends: figure.statics_at(sections.bends),
            child_items: figure.statics_at(sections.child_items),
            tethers: figure.statics_at(sections.tethers),
            plan: figure.statics_at(sections.plan),
            triangles: figure.statics_at(sections.triangles),
            incident_starts: figure.statics_at(sections.incident_starts),
            incident: figure.statics_at(sections.incident),
            normals: figure.normals.address(),
            pieces: figure.frame.address() + figure.frame_layout.pieces,
            piece_vecs: figure.frame.address() + figure.frame_layout.pieces,
            padding: 0,
            geometry: figure.scratch_at(scratch.geometry),
            contacts: figure.contacts.address(),
            figures: context.table,
            body_from: figure.held_body(),
            body_to: figure.body_at(1),
            body_triangles: figure.statics_at(sections.body_triangles),
            body_rest: figure.statics_at(sections.body_rest),
            colliders_from: figure.colliders_at(0),
            colliders_to: figure.colliders_at(1),
            planes_from: figure.planes_at(0),
            planes_to: figure.planes_at(1),
            cells: self.grid.cells.address(),
            items: self.grid.items.address(),
            spheres: self.grid.spheres.address(),
            large: self.grid.large.address(),
            nearest: figure.scratch_at(scratch.nearest),
            step_motion: figure.posed_at(posed.step_motion),
            grabbed: figure.grabbed(),
            grabs_from: figure.grabs_at(0),
            grabs_to: figure.grabs_at(1),
            followers: figure.statics_at(sections.followers),
            range: [0, figure.count(), 0, figure.topology.triangles.len() as u32],
            colours: [0; 4],
            bends_range: [0; 4],
            figure: [
                context.index,
                figure.colliders.len() as u32,
                self.settings.effort.iterations,
                u32::from(step_plan.settling),
            ],
            steps: [context.substeps, 0, 0, 0],
            flags: [u32::from(floor.is_some()), step_plan.grabbed, 0, 0],
            step: [
                h,
                environment.time,
                floor.unwrap_or(0.0),
                self.settings.step_span(),
            ],
            gravity: self.settings.gravity.extend(0.0).to_array(),
            wind: environment.wind.extend(environment.turbulence).to_array(),
        }
    }

    pub(crate) fn solve_job(
        &self,
        figure: &Figure,
        step_plan: &StepPlan,
        group: &Group,
        context: &Context<'_>,
    ) -> JobRecord {
        JobRecord {
            range: [
                group.particles.first,
                group.particles.count,
                group.triangles.first,
                group.triangles.count,
            ],
            colours: [group.plan, group.colours, 0, 0],
            bends_range: [
                group.bends.first,
                group.bends.count,
                group.followers.first,
                group.followers.count,
            ],
            ..self.probe_job(figure, step_plan, context)
        }
    }
}
