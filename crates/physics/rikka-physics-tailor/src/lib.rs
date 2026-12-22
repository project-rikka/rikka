mod analysis;
mod asset;
mod bind;
mod body;
mod budget;
mod build;
mod cloth_settings;
mod constraints;
mod error;
mod figure;
mod frame;
mod geometry;
mod grab;
mod key;
mod layers;
mod loose;
mod outside;
mod pick;
mod preset;
mod proxy;
mod relief;
mod separate;
mod sheet;
mod strands;
mod style;
mod support;
mod tuning;
mod wearer;
mod wind;

const PARALLEL: rikka_parallel::Parallel = rikka_parallel::Parallel::new();

pub use analysis::{AnalyzedPiece, ClothAnalysis};
pub use asset::{
    Anchor, Bend, BindTarget, Body, BodyCollider, BodyShape, BodyVertex, ClothAsset, Edge,
    EdgeKind, Influence, Limb, MAX_INFLUENCES, MAX_STRAND_NODES, Particle, Piece, PieceKey,
    PieceKind, StrandBinding, StrandNode, StrandWeight, Tether, VertexBinding,
};
pub use budget::{Budget, Quality};
pub use cloth_settings::{ClothSettings, Paint, PieceSettings, Role};
pub use error::{Error, Result};
pub use frame::{DrapedVertex, Frame, particle_normals};
pub use grab::{Arm, Fastening, Grab, Handling, MAX_GRABS, Touch};
pub use key::VertexKey;
pub use loose::{Loose, Obstacles};
pub use pick::{ParticlePick, PickWeight};
pub use preset::Preset;
pub use style::{CURVE_SAMPLES, Curve, Flutter, Inertia, Style};
pub use tuning::ClothTuning;
pub use wearer::{Garment, GarmentVertex, Wearer};
pub use wind::{Airflow, Wind};
