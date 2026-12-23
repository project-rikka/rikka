use std::path::Path;

use animator_document::Motion;
use rikka_media_format::Kind;
use rikka_model::ModelFile;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    Pmx,
    Vrm,
    Rk3d,
    Fbx,
    Gltf,
    Glb,
    Blend,
    Stl,
    Vmd,
    Vrma,
    Bvh,
    Motion,
    Sound(&'static str),
    Video(&'static str),
    Image(&'static str),
}

impl Format {
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Format> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        let format = match extension.as_str() {
            "pmx" => Format::Pmx,
            "vrm" => Format::Vrm,
            "rk3d" => Format::Rk3d,
            "fbx" => Format::Fbx,
            "gltf" => Format::Gltf,
            "glb" => Format::Glb,
            "blend" => Format::Blend,
            "stl" => Format::Stl,
            "vmd" => Format::Vmd,
            "vrma" => Format::Vrma,
            "bvh" => Format::Bvh,
            extension if extension == Motion::EXTENSION => Format::Motion,
            _ => {
                let media = rikka_media_format::Format::from_path(path)?;
                match media.kind() {
                    Kind::Sound => Format::Sound(media.name()),
                    Kind::Movie => Format::Video(media.name()),
                    Kind::Picture => Format::Image(media.name()),
                }
            }
        };
        Some(format)
    }

    #[must_use]
    pub fn of_model(file: &ModelFile) -> Option<Format> {
        Format::from_path(file.path()).or_else(|| Format::from_path(Path::new(file.member()?)))
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Format::Pmx => "PMX",
            Format::Vrm => "VRM",
            Format::Rk3d => "RK3D",
            Format::Fbx => "FBX",
            Format::Gltf => "glTF",
            Format::Glb => "GLB",
            Format::Blend => "Blend",
            Format::Stl => "STL",
            Format::Vmd => "VMD",
            Format::Vrma => "VRMA",
            Format::Bvh => "BVH",
            Format::Motion => "Rikka Motion",
            Format::Sound(name) | Format::Video(name) | Format::Image(name) => name,
        }
    }

    #[must_use]
    pub const fn is_listed(self) -> bool {
        !matches!(self, Format::Video(_) | Format::Image(_))
    }

    #[must_use]
    pub const fn is_model(self) -> bool {
        matches!(
            self,
            Format::Pmx
                | Format::Vrm
                | Format::Rk3d
                | Format::Fbx
                | Format::Gltf
                | Format::Glb
                | Format::Blend
                | Format::Stl
        )
    }

    pub(crate) const fn cost(self) -> Cost {
        match self {
            Format::Pmx
            | Format::Vmd
            | Format::Bvh
            | Format::Stl
            | Format::Blend
            | Format::Video(_)
            | Format::Image(_) => Cost::Header,
            Format::Vrm
            | Format::Vrma
            | Format::Gltf
            | Format::Glb
            | Format::Motion
            | Format::Sound(_) => Cost::Document,
            Format::Fbx | Format::Rk3d => Cost::Import,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Cost {
    Header,
    Document,
    Import,
}
