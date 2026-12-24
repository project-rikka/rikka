//! Rikka's 3D model format, `.rk3d`: one body, any number of outfits, one file.
//!
//! A [`Document`] is the whole model in memory. [`Document::save`] refuses models that
//! contradict themselves and reads every file back before it replaces the old one;
//! [`Document::load`] accepts only files that are spelled in the one canonical way, so equal
//! models have equal fingerprints. [`Document::resolve`] works out what an outfit shows, and
//! [`compare`] tells two versions apart element by element.

mod array;
mod basis;
mod change;
mod digest;
mod document;
mod edit;
mod error;
mod expression;
mod json;
mod key;
mod mesh;
mod reference;
mod resolve;
mod store;
mod validate;
mod visit;

const PARALLEL: rikka_parallel::Parallel = rikka_parallel::Parallel::new();

pub use array::{Array, ArrayEdit, Element};
pub use basis::ApprovalState;
pub use change::{
    Adopted, Branches, Change, Changes, ColumnChange, Conflict, DocumentChange, ImageChange,
    MeshChange, PatchError, Rename, Row, RowChange, RowKey, Step, SurfaceDifference, compare,
    compare_branches, compare_surfaces,
};
pub use digest::{Digest, Hasher, InvalidHexadecimal, Lineage, ModelId};
pub use document::*;
pub use edit::{EditError, ElementNames, Mention};
pub use error::{Error, Result};
pub use json::JsonError;
pub use key::{InvalidKey, Key, KeyMaker};
pub use mesh::{
    Attribute, AttributeValues, ColorDeltas, ColorLayer, CornerDeltas, CornerId, EdgeFlags,
    ElementKind, IdLost, InBetween, Mesh, Morph, MorphCategory, MorphShape, Origin, REGION_PREFIX,
    Region, Skinning, Spherical, Topology, Triangles, UvMap, Weights,
};
pub use reference::{ElementRef, InvalidReference, Owner, PartRef, Scope, Selected, Selection};
pub use resolve::{Hidden, Notice, Resolved, Worn};
pub use store::{
    Condition, EXTENSION, Loaded, MEDIA_TYPE, Overwrite, PartialDocument, Pieces, Reader, Salvaged,
};
pub use validate::{Place, Problem, Problems, Report};
