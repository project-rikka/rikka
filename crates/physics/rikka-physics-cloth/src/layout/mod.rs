mod bake;
mod borders;
mod chain;
mod colouring;
mod records;
mod topology;
pub(crate) mod validate;

pub(crate) use bake::{Sections, bake};
pub(crate) use records::{
    AIM_VECS, CONTACT_WORDS, ColliderRecord, FigureRecord, GEOMETRY_VECS, GOAL_VECS,
    JUDGED_PER_GROUP, JobRecord, NEAREST_WORDS, PLANE_VECS, PUSH_WORDS, PieceRecord, SurfaceRecord,
    TANGLE_WORDS, TARGET_VECS, limb_code,
};
pub(crate) use topology::{BEND_CORNERS, Group, Topology};
