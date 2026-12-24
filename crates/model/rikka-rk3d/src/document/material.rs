use std::collections::BTreeMap;
use std::sync::Arc;

use glam::{Vec2, Vec3, Vec4};
use rikka_model_core::ToonSurface;
use serde::{Deserialize, Serialize};

use super::{Names, Paint, PaintNode};
use crate::key::Key;
use crate::reference::{ElementRef, Owner, Scope};

/// The materials and images of the body or of one outfit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Materials {
    pub images: BTreeMap<Key, Image>,
    pub materials: BTreeMap<Key, Material>,
}

/// An encoded image, kept byte for byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub name: String,
    pub format: ImageFormat,
    pub bytes: Arc<[u8]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
    Tga,
    Hdr,
    Exr,
    Ktx2,
    Bmp,
}

impl ImageFormat {
    #[must_use]
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Tga => "tga",
            Self::Hdr => "hdr",
            Self::Exr => "exr",
            Self::Ktx2 => "ktx2",
            Self::Bmp => "bmp",
        }
    }

    /// Tells the format from the first bytes, and Targa images from their header.
    #[must_use]
    pub fn detect(bytes: &[u8]) -> Option<ImageFormat> {
        let starts = |magic: &[u8]| bytes.starts_with(magic);
        if starts(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if starts(b"\xff\xd8\xff") {
            Some(Self::Jpeg)
        } else if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            Some(Self::Webp)
        } else if starts(b"#?RADIANCE") || starts(b"#?RGBE") {
            Some(Self::Hdr)
        } else if starts(b"\x76\x2f\x31\x01") {
            Some(Self::Exr)
        } else if starts(b"\xabKTX 20\xbb\r\n\x1a\n") {
            Some(Self::Ktx2)
        } else if starts(b"BM") {
            Some(Self::Bmp)
        } else {
            is_targa(bytes).then_some(Self::Tga)
        }
    }
}

fn is_targa(bytes: &[u8]) -> bool {
    let Some(header) = bytes.get(..18) else {
        return false;
    };
    header[1] <= 1
        && matches!(header[2], 1 | 2 | 3 | 9 | 10 | 11)
        && matches!(header[16], 8 | 15 | 16 | 24 | 32)
        && header[12..14] != [0, 0]
        && header[14..16] != [0, 0]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    pub name: String,
    #[serde(default, skip_serializing_if = "Names::is_empty")]
    pub names: Names,
    pub base_color: Vec4,
    pub emissive: Vec3,
    pub alpha: AlphaMode,
    /// The least opacity that shows when `alpha` is `mask`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutoff: Option<f32>,
    pub double_sided: bool,
    pub casts_shadow: bool,
    pub receives_shadow: bool,
    pub shading: Shaded,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub textures: BTreeMap<TextureSlot, TextureUse>,
    /// How the images of these textures were painted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paint: Option<Box<Paint>>,
    #[serde(default, skip_serializing_if = "MaterialTargets::is_empty")]
    pub targets: MaterialTargets,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AlphaMode {
    #[default]
    Opaque,
    Mask,
    Blend,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Shaded {
    Pbr(PbrShading),
    Toon(ToonShading),
    Unlit(UnlitShading),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PbrShading {
    pub metallic: f32,
    pub roughness: f32,
    pub normal_scale: f32,
    pub occlusion_strength: f32,
    pub diffuse_roughness: f32,
    pub thin_walled: bool,
    pub specular_weight: f32,
    pub specular_color: Vec3,
    pub specular_ior: f32,
    pub anisotropy_strength: f32,
    pub anisotropy_rotation: f32,
    pub coat_weight: f32,
    pub coat_roughness: f32,
    pub coat_color: Vec3,
    pub coat_ior: f32,
    pub coat_normal_scale: f32,
    pub coat_darkening: f32,
    pub sheen_weight: f32,
    pub sheen_color: Vec3,
    pub sheen_roughness: f32,
    pub transmission_weight: f32,
    pub transmission_thickness: f32,
    pub attenuation_color: Vec3,
    /// Without it, light is not absorbed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attenuation_distance: Option<f32>,
    pub dispersion: f32,
    pub subsurface_weight: f32,
    pub subsurface_color: Vec3,
    pub subsurface_radius: Vec3,
    pub subsurface_anisotropy: f32,
    pub iridescence_weight: f32,
    pub iridescence_ior: f32,
    pub iridescence_thickness_min: f32,
    pub iridescence_thickness_max: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToonKind {
    #[default]
    Mtoon,
    Mmd,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MatcapMode {
    #[default]
    Add,
    Multiply,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToonShading {
    pub flavor: ToonKind,
    pub shade_color: Vec3,
    pub shading_shift: f32,
    pub shading_shift_scale: f32,
    pub shading_toony: f32,
    pub gi_equalization: f32,
    pub normal_scale: f32,
    pub matcap_color: Vec3,
    pub matcap_mode: MatcapMode,
    pub rim_color: Vec3,
    pub rim_fresnel_power: f32,
    pub rim_lift: f32,
    pub rim_lighting_mix: f32,
    pub outline: Outlined,
    pub scroll: Vec2,
    pub spin: f32,
    pub transparent_depth_write: bool,
    pub render_order: i32,
    pub surface: ToonSurface,
    pub specular: Vec3,
    pub specular_power: f32,
    pub ambient: Vec3,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutlineMode {
    #[default]
    None,
    /// The width is in metres.
    World,
    /// The width is a share of the picture's height.
    Screen,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outlined {
    pub mode: OutlineMode,
    pub width: f32,
    pub color: Vec3,
    pub opacity: f32,
    pub lighting_mix: f32,
}

/// Shows the base colour as it is, whatever light falls on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnlitShading {
    pub transparent_depth_write: bool,
    pub render_order: i32,
    pub surface: ToonSurface,
}

macro_rules! texture_slots {
    ($($slot:ident),* $(,)?) => {
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        #[serde(rename_all = "kebab-case")]
        pub enum TextureSlot {
            $($slot),*
        }

        impl TextureSlot {
            pub const ALL: &'static [TextureSlot] = &[$(Self::$slot),*];
        }
    };
}

texture_slots!(
    Anisotropy,
    BaseColor,
    Coat,
    CoatNormal,
    CoatRoughness,
    Detail,
    Emissive,
    Iridescence,
    IridescenceThickness,
    Matcap,
    MetallicRoughness,
    Normal,
    Occlusion,
    OutlineWidth,
    Rim,
    Shade,
    ShadingRamp,
    ShadingShift,
    SheenColor,
    SheenRoughness,
    Specular,
    SpecularColor,
    Thickness,
    Transmission,
    UvAnimationMask,
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Wrapping {
    #[default]
    Repeat,
    Mirror,
    Clamp,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Filtering {
    #[default]
    Linear,
    Nearest,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TextureChannelUse {
    /// The channel the slot reads in glTF.
    #[default]
    Convention,
    Red,
    Green,
    Blue,
    Alpha,
}

/// How a material reads a picture. Offsets move from the lower left corner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextureUse {
    pub image: ElementRef,
    /// The UV map of the mesh; its first one when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uv: Option<Key>,
    pub offset: Vec2,
    pub scale: Vec2,
    pub rotation: f32,
    pub wrap_u: Wrapping,
    pub wrap_v: Wrapping,
    pub filter: Filtering,
    pub channel: TextureChannelUse,
}

impl TextureUse {
    #[must_use]
    pub fn new(image: ElementRef) -> TextureUse {
        TextureUse {
            image,
            uv: None,
            offset: Vec2::ZERO,
            scale: Vec2::ONE,
            rotation: 0.0,
            wrap_u: Wrapping::Repeat,
            wrap_v: Wrapping::Repeat,
            filter: Filtering::Linear,
            channel: TextureChannelUse::Convention,
        }
    }
}

/// Values the shared fields cannot say.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialTargets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub liltoon: Option<LilToon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmd: Option<MmdMaterial>,
}

impl MaterialTargets {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.liltoon.is_none() && self.mmd.is_none()
    }
}

/// The properties of a lilToon material under their own names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LilToon {
    /// The asset id of the shader, which picks the variant.
    pub shader: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_queue: Option<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub numbers: BTreeMap<String, f32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<String, Vec4>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub textures: BTreeMap<String, LilToonTexture>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LilToonTexture {
    pub image: ElementRef,
    pub offset: Vec2,
    pub scale: Vec2,
    pub wrap_u: Wrapping,
    pub wrap_v: Wrapping,
    pub filter: Filtering,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MmdSphere {
    #[default]
    None,
    Multiply,
    Add,
    SubTexture,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum MmdToon {
    #[default]
    None,
    Shared {
        index: u8,
    },
    Texture {
        image: ElementRef,
    },
}

/// The values of a PMX material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MmdMaterial {
    pub diffuse: Vec4,
    pub specular: Vec3,
    pub specular_power: f32,
    pub ambient: Vec3,
    pub double_sided: bool,
    pub ground_shadow: bool,
    pub casts_shadow: bool,
    pub receives_shadow: bool,
    pub outline: bool,
    pub vertex_color: bool,
    pub points: bool,
    pub lines: bool,
    pub edge_color: Vec4,
    pub edge_size: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<ElementRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sphere: Option<ElementRef>,
    pub sphere_mode: MmdSphere,
    pub toon: MmdToon,
    pub memo: String,
}

impl Material {
    /// Every image the material reads, its painting included.
    #[must_use]
    pub fn images(&self) -> Vec<&ElementRef> {
        let painted = self
            .paint
            .iter()
            .flat_map(|paint| paint.nodes.values())
            .filter_map(PaintNode::image);
        let liltoon = self
            .targets
            .liltoon
            .iter()
            .flat_map(|liltoon| liltoon.textures.values());
        let mmd = self.targets.mmd.iter().flat_map(|mmd| {
            let toon = match &mmd.toon {
                MmdToon::Texture { image } => Some(image),
                MmdToon::None | MmdToon::Shared { .. } => None,
            };
            [mmd.texture.as_ref(), mmd.sphere.as_ref(), toon]
        });
        self.textures
            .values()
            .map(|texture| &texture.image)
            .chain(liltoon.map(|texture| &texture.image))
            .chain(mmd.flatten())
            .chain(painted)
            .collect()
    }
}

impl Material {
    pub(crate) fn name_images_from(&mut self, owner: &Owner) {
        let home = Scope::Owner(owner.clone());
        let name = |image: &mut ElementRef| *image = image.resolved(&home);
        self.textures
            .values_mut()
            .for_each(|texture| name(&mut texture.image));
        if let Some(paint) = &mut self.paint {
            paint
                .nodes
                .values_mut()
                .filter_map(PaintNode::image_mut)
                .for_each(name);
        }
        if let Some(liltoon) = &mut self.targets.liltoon {
            liltoon
                .textures
                .values_mut()
                .for_each(|texture| name(&mut texture.image));
        }
        if let Some(mmd) = &mut self.targets.mmd {
            mmd.texture.iter_mut().chain(&mut mmd.sphere).for_each(name);
            if let MmdToon::Texture { image } = &mut mmd.toon {
                *image = image.resolved(&home);
            }
        }
    }
}
