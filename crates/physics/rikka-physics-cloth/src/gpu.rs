use rikka_gpu::Compute;
use rikka_physics_gpu::NamedKernel;

use crate::error::Result;

const CACHED_PARTICLES: u32 = 1024;
const CACHED_BYTES: u32 = 16;
const SOLVER_SHARED_BYTES: u32 = 4 + 64 * 4 + 2 * 256 * 3 * 16;

rikka_physics_gpu::kernels! {
    pub(crate) struct Kernels from cloth_kernels {
        skin_body => SKIN_BODY_COMP,
        targets => TARGETS_COMP,
        normals => NORMALS_COMP,
        drape => DRAPE_COMP,
        obstacles => OBSTACLES_COMP,
        probe => PROBE_COMP,
        absorb => ABSORB_COMP,
        hash => HASH_COMP,
        guard_gather => GUARD_GATHER_COMP,
        guard_grid => GUARD_GRID_COMP,
        guard_pairs => GUARD_PAIRS_COMP,
        guard_size => GUARD_SIZE_COMP,
        guard_judge => GUARD_JUDGE_COMP,
        guard_advance => GUARD_ADVANCE_COMP,
        guard_scatter => GUARD_SCATTER_COMP,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Variant {
    Cached,
    Global,
}

pub(crate) struct Solvers {
    cached: Option<NamedKernel>,
    global: NamedKernel,
}

impl Solvers {
    pub(crate) fn new(compute: &Compute) -> Result<Solvers> {
        let fits =
            CACHED_PARTICLES * CACHED_BYTES + SOLVER_SHARED_BYTES <= compute.workgroup_memory();
        let cached = if fits {
            Some(NamedKernel::load(
                compute,
                cloth_kernels::SOLVE_CACHED_COMP,
                "solve_cached",
            )?)
        } else {
            None
        };
        Ok(Solvers {
            cached,
            global: NamedKernel::load(compute, cloth_kernels::SOLVE_GLOBAL_COMP, "solve_global")?,
        })
    }

    pub(crate) fn variant(&self, particles: u32) -> Variant {
        if self.cached.is_some() && particles <= CACHED_PARTICLES {
            Variant::Cached
        } else {
            Variant::Global
        }
    }

    pub(crate) fn kernel(&self, variant: Variant) -> &NamedKernel {
        match variant {
            Variant::Cached => self.cached.as_ref().unwrap_or(&self.global),
            Variant::Global => &self.global,
        }
    }
}
