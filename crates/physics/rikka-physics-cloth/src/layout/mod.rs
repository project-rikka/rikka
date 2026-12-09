mod bake;
mod chain;
mod colouring;
mod records;
mod topology;
pub(crate) mod validate;

pub(crate) use bake::{Sections, bake};
pub(crate) use records::{
    AIM_VECS, CONTACT_WORDS, ColliderRecord, FigureRecord, GEOMETRY_VECS, GOAL_VECS, JobRecord,
    NEAREST_WORDS, NONE, PLANE_VECS, PieceRecord, TARGET_VECS, limb_code,
};
pub(crate) use topology::{BEND_CORNERS, Group, Topology};
