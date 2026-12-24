//! Turns `.rk3d` documents into models and models into documents.
//!
//! [`to_model`] shows one outfit as a model that the exporters of VRM, PMX, FBX and glTF can
//! write, and [`to_unity_package`] writes avatars for VRChat. [`from_model`] makes a document
//! from a model any importer read, and [`add_outfit`] puts the clothes of a model on the body of
//! a document; [`FromFile`] does both with a file. [`Rk3dFiles`] lets programs that open models
//! open `.rk3d` files, one member per outfit.

mod container;
mod displayed;
mod error;
mod export;
mod import;
mod mmd_names;
mod skinning;
mod slots;
mod unity_axes;
mod unity_names;
mod uv;

pub use container::{BODY, Rk3dFiles, outfit_of};
pub use error::{Error, Result};
pub use export::{
    IMPORTER, Purpose, UnityContents, UnityNeed, UnityPackage, to_model, to_model_without,
    to_unity_package,
};
pub use import::{Added, Converted, FromFile, FromModel, add_outfit, from_model};
