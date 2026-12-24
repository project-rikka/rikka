mod blend;
mod bvh;
mod document;
mod fault;
mod gltf;
mod imported;
mod pmx;
mod sound;
mod stl;
mod vmd;

use std::path::Path;
use std::sync::Arc;

use rikka_model::ModelFile;
use rikka_types::CancelToken;

use crate::details::Details;
use crate::format::Format;

pub(crate) use fault::Fault;
pub(crate) use gltf::embedded_range;

pub(crate) fn read(
    path: &Path,
    member: Option<&str>,
    format: Format,
    cancel: &CancelToken,
) -> Result<Details, Fault> {
    if member.is_some() {
        return imported::read(&ModelFile::from_parts(path, member), cancel);
    }
    match format {
        Format::Pmx => pmx::read(path),
        Format::Vmd => vmd::read(path),
        Format::Bvh => bvh::read(path),
        Format::Vrm | Format::Gltf | Format::Glb | Format::Vrma => gltf::read(path, format),
        Format::Fbx | Format::Rk3d => imported::read(&ModelFile::new(path), cancel),
        Format::Blend => blend::read(path),
        Format::Stl => stl::read(path),
        Format::Motion => document::read(path),
        Format::Sound(_) => sound::read(path),
        Format::Video(_) | Format::Image(_) => Err(Fault::Foreign("library")),
    }
}

pub(crate) fn details(read: Result<Details, Fault>) -> Details {
    read.unwrap_or_else(|fault| Details::Unreadable(Arc::from(fault.to_string())))
}
