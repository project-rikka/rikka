use rikka_colorimetry::TransferFunction;
use rikka_model_core::glam::{Vec3, Vec4};
use rikka_model_core::{
    Alpha, Material, MaterialTextures, Outline, OutlineWidth, Pbr, Shading, TextureId, Toon,
    ToonFlavor, ToonSurface, UvTransform,
};

use crate::asset::{Guid, TexEnv, UnityMaterial};
use crate::writing::UnityYaml;

const BUILTIN_EXTRA: Guid = Guid::new(0x0000_0000_0000_0000_f000_0000_0000_0000);
const STANDARD: i64 = 46;
const STANDARD_SPECULAR: i64 = 45;

const BASE_TEXTURES: &[&str] = &["_MainTex", "_BaseMap", "_BaseColorMap"];
const BASE_COLORS: &[&str] = &["_Color", "_BaseColor"];

const CULL_OFF: f32 = 0.0;
const BLEND_ZERO: f32 = 0.0;
const ALPHA_TEST_QUEUE: i32 = 2450;
const TRANSPARENT_QUEUE: i32 = 3000;
const RENDER_ORDER_REACH: i32 = 9;

const LILTOON_VERSION: &str = "_lilToonVersion";
const LILTOON_OPAQUE: i32 = 0;
const LILTOON_CUTOUT: i32 = 1;
const LILTOON_TRANSPARENT: i32 = 2;
const LILTOON_MATCAP_ADD: i32 = 1;

/// How wide lilToon draws an outline of width 1.
pub const LILTOON_OUTLINE_METRES: f32 = 0.01;

/// How a material of Unity treats what is not opaque.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnityBlending {
    Opaque,
    Cutout,
    Transparent,
}

impl UnityBlending {
    /// The number lilToon keeps for it in `_TransparentMode`.
    #[must_use]
    pub fn liltoon_mode(self) -> i32 {
        match self {
            Self::Opaque => LILTOON_OPAQUE,
            Self::Cutout => LILTOON_CUTOUT,
            Self::Transparent => LILTOON_TRANSPARENT,
        }
    }
}

/// The shader of lilToon for such a material.
#[must_use]
pub fn liltoon_shader(mode: UnityBlending, outline: bool) -> Guid {
    LILTOON
        .iter()
        .find(|variant| variant.mode == mode && variant.outline == outline)
        .expect("every mode has a shader with and without an outline")
        .shader
}

/// Points at the standard shader that comes with Unity.
#[must_use]
pub fn standard_shader() -> UnityYaml {
    UnityYaml::built_in(STANDARD, BUILTIN_EXTRA)
}

struct Variant {
    shader: Guid,
    mode: UnityBlending,
    outline: bool,
}

const fn variant(shader: u128, mode: UnityBlending, outline: bool) -> Variant {
    Variant {
        shader: Guid::new(shader),
        mode,
        outline,
    }
}

const LILTOON: &[Variant] = &[
    variant(
        0xdf12117ecd77c31469c224178886498e,
        UnityBlending::Opaque,
        false,
    ),
    variant(
        0xefa77a80ca0344749b4f19fdd5891cbe,
        UnityBlending::Opaque,
        true,
    ),
    variant(
        0x85d6126cae43b6847aff4b13f4adb8ec,
        UnityBlending::Cutout,
        false,
    ),
    variant(
        0x3b4aa19949601f046a20ca8bdaee929f,
        UnityBlending::Cutout,
        true,
    ),
    variant(
        0x165365ab7100a044ca85fc8c33548a62,
        UnityBlending::Transparent,
        false,
    ),
    variant(
        0x3c79b10c7e0b2784aaa4c2f8dd17d55e,
        UnityBlending::Transparent,
        true,
    ),
    variant(
        0xb269573b9937b8340b3e9e191a3ba5a8,
        UnityBlending::Transparent,
        false,
    ),
    variant(
        0x9cf054060007d784394b8b0bb703e441,
        UnityBlending::Transparent,
        true,
    ),
    variant(
        0x381af8ba8e1740a41b9768ccfb0416c2,
        UnityBlending::Opaque,
        false,
    ),
    variant(
        0x583a88005abb81a4ebbce757b4851a0d,
        UnityBlending::Opaque,
        true,
    ),
    variant(
        0xb957dce3d03ff5445ac989f8de643c7f,
        UnityBlending::Cutout,
        false,
    ),
    variant(
        0x8cf5267d397b04846856f6d3d9561da0,
        UnityBlending::Cutout,
        true,
    ),
    variant(
        0x0e3ece1bd59542743bccadb21f68318e,
        UnityBlending::Transparent,
        false,
    ),
    variant(
        0x1c12a37046f07ac4486881deaf0187ea,
        UnityBlending::Transparent,
        true,
    ),
    variant(
        0x82226adb1a0b8c4418f574cfdcf523da,
        UnityBlending::Transparent,
        false,
    ),
    variant(
        0x3eef4aee6ba0de047b0d40409ea2891c,
        UnityBlending::Opaque,
        false,
    ),
    variant(
        0xc6d605ee23b18fc46903f38c67db701f,
        UnityBlending::Opaque,
        true,
    ),
    variant(
        0xbbfffd5515b843c41a85067191cbf687,
        UnityBlending::Cutout,
        false,
    ),
    variant(
        0x5ba517885727277409feada18effa4a6,
        UnityBlending::Cutout,
        true,
    ),
    variant(
        0xafa1a194f5a2fd243bda3a17bca1b36e,
        UnityBlending::Transparent,
        false,
    ),
    variant(
        0x9b0c2630b12933248922527d4507cfa9,
        UnityBlending::Transparent,
        true,
    ),
    variant(
        0x90f83c35b0769a748abba5d0880f36d5,
        UnityBlending::Transparent,
        false,
    ),
    variant(
        0x7e61dbad981ad4f43a03722155db1c6a,
        UnityBlending::Transparent,
        true,
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    BaseColor,
    Normal,
    Emissive,
    Occlusion,
    Shade,
    Matcap,
    OutlineWidth,
}

impl Slot {
    pub(crate) fn of(self, textures: &mut MaterialTextures) -> &mut Option<TextureId> {
        match self {
            Self::BaseColor => &mut textures.base_color,
            Self::Normal => &mut textures.normal,
            Self::Emissive => &mut textures.emissive,
            Self::Occlusion => &mut textures.occlusion,
            Self::Shade => &mut textures.shade,
            Self::Matcap => &mut textures.matcap,
            Self::OutlineWidth => &mut textures.outline_width,
        }
    }
}

pub(crate) struct Look {
    pub(crate) material: Material,
    pub(crate) textures: Vec<(Slot, Guid)>,
}

pub(crate) struct RenderOrders(Vec<i32>);

impl RenderOrders {
    pub(crate) fn new(queues: impl IntoIterator<Item = i32>) -> Self {
        let mut queues: Vec<i32> = queues.into_iter().collect();
        queues.sort_unstable();
        queues.dedup();
        Self(queues)
    }

    fn offset(&self, queue: Option<i32>) -> i32 {
        queue
            .and_then(|queue| self.0.iter().position(|known| *known == queue))
            .map_or(0, |place| {
                (place as i32 - self.0.len() as i32 + 1).clamp(-RENDER_ORDER_REACH, 0)
            })
    }
}

enum Shader {
    LilToon(Option<&'static Variant>),
    Standard { specular: bool },
    Other,
}

impl Shader {
    fn identify(unity: &UnityMaterial) -> Self {
        let known = unity
            .shader
            .and_then(|shader| LILTOON.iter().find(|variant| variant.shader == shader.guid));
        match unity.shader {
            _ if known.is_some() || unity.float(LILTOON_VERSION).is_some() => Self::LilToon(known),
            Some(shader) if shader.guid == BUILTIN_EXTRA && shader.file_id == STANDARD => {
                Self::Standard { specular: false }
            }
            Some(shader) if shader.guid == BUILTIN_EXTRA && shader.file_id == STANDARD_SPECULAR => {
                Self::Standard { specular: true }
            }
            _ => Self::Other,
        }
    }
}

pub(crate) fn alpha(unity: &UnityMaterial) -> Alpha {
    let declared = match Shader::identify(unity) {
        Shader::LilToon(Some(variant)) => Some(variant.mode),
        Shader::LilToon(None) => match unity.float("_TransparentMode").map(|mode| mode as i32) {
            Some(LILTOON_CUTOUT) => Some(UnityBlending::Cutout),
            Some(LILTOON_TRANSPARENT) => Some(UnityBlending::Transparent),
            _ => None,
        },
        Shader::Standard { .. } | Shader::Other => None,
    };
    match declared.unwrap_or_else(|| blend_state(unity)) {
        UnityBlending::Opaque => Alpha::Opaque,
        UnityBlending::Cutout => Alpha::Mask {
            cutoff: unity.float("_Cutoff").unwrap_or(0.5),
        },
        UnityBlending::Transparent => Alpha::Blend,
    }
}

pub(crate) fn is_liltoon(unity: &UnityMaterial) -> bool {
    matches!(Shader::identify(unity), Shader::LilToon(_))
}

pub(crate) fn look(
    original: &Material,
    unity: &UnityMaterial,
    orders: &RenderOrders,
    texture_name: impl Fn(Guid) -> Option<String>,
) -> Look {
    match Shader::identify(unity) {
        Shader::LilToon(variant) => lil_toon(
            &original.name,
            unity,
            variant.is_some_and(|variant| variant.outline),
            orders,
            texture_name,
        ),
        Shader::Standard { specular } => standard(&original.name, unity, specular),
        Shader::Other => other(original, unity),
    }
}

fn lil_toon(
    name: &str,
    unity: &UnityMaterial,
    outlined: bool,
    orders: &RenderOrders,
    texture_name: impl Fn(Guid) -> Option<String>,
) -> Look {
    let mut material = Material::new(name);
    let mut textures = Vec::new();
    surface(&mut material, unity, &mut textures);
    let base = base_texture(unity).map(|env| env.texture);

    let normal_scale = match unity.is_on("_UseBumpMap") {
        true => {
            textures.extend(
                unity
                    .texture("_BumpMap")
                    .map(|map| (Slot::Normal, map.texture)),
            );
            unity.float("_BumpScale").unwrap_or(1.0)
        }
        false => 1.0,
    };

    if unity.is_on("_UseEmission") {
        let blend = unity.float("_EmissionBlend").unwrap_or(1.0);
        material.emissive = strength_colour(unity, "_EmissionColor") * blend;
        textures.extend(
            unity
                .texture("_EmissionMap")
                .map(|map| (Slot::Emissive, map.texture)),
        );
    }

    let shadowed = unity.float("_UseShadow").is_none_or(|on| on >= 0.5);
    let (shade_color, shading_shift, shading_toony) = match shadowed {
        true => {
            let strength = unity
                .float("_ShadowStrength")
                .unwrap_or(1.0)
                .clamp(0.0, 1.0);
            let colour = unity.color("_ShadowColor").map_or(Vec3::ONE, linear);
            let border = unity.float("_ShadowBorder").unwrap_or(0.5);
            let blur = unity.float("_ShadowBlur").unwrap_or(0.1);
            (
                Vec3::ONE.lerp(colour, strength),
                (1.0 - 2.0 * border).clamp(-1.0, 1.0),
                (1.0 - blur).clamp(0.0, 1.0),
            )
        }
        false => (Vec3::ONE, 0.0, 1.0),
    };
    let shade = unity
        .texture("_ShadowColorTex")
        .filter(|_| shadowed)
        .map(|env| env.texture)
        .or(base);
    textures.extend(shade.map(|shade| (Slot::Shade, shade)));

    let matcap = unity.texture("_MatCapTex").filter(|_| {
        unity.is_on("_UseMatCap")
            && unity.float("_MatCapBlendMode").map(|mode| mode as i32) == Some(LILTOON_MATCAP_ADD)
            && unity.texture("_MatCapBlendMask").is_none()
    });
    let matcap_color = match matcap {
        Some(env) => {
            textures.push((Slot::Matcap, env.texture));
            strength_colour(unity, "_MatCapColor") * unity.float("_MatCapBlend").unwrap_or(1.0)
        }
        None => Vec3::ONE,
    };

    let outline = match outlined {
        true => {
            textures.extend(
                unity
                    .texture("_OutlineWidthMask")
                    .map(|mask| (Slot::OutlineWidth, mask.texture)),
            );
            Outline {
                width: OutlineWidth::World(
                    unity.float("_OutlineWidth").unwrap_or(0.0) * LILTOON_OUTLINE_METRES,
                ),
                color: unity.color("_OutlineColor").map_or(Vec3::ZERO, linear),
                lighting_mix: unity.float("_OutlineEnableLighting").unwrap_or(1.0),
                ..Outline::default()
            }
        }
        false => Outline::default(),
    };

    let blended = material.alpha == Alpha::Blend;
    material.shading = Shading::Toon(Toon {
        flavor: ToonFlavor::MToon,
        shade_color: shade_color * material.base_color.truncate(),
        shading_shift,
        shading_toony,
        normal_scale,
        matcap_color,
        outline,
        transparent_depth_write: blended && unity.is_on("_ZWrite"),
        render_order: match blended {
            true => orders.offset(unity.queue),
            false => 0,
        },
        surface: ToonSurface::classify(name, base.and_then(texture_name).as_deref()),
        ..Toon::default()
    });
    Look { material, textures }
}

fn standard(name: &str, unity: &UnityMaterial, specular: bool) -> Look {
    let mut material = Material::new(name);
    let mut textures = Vec::new();
    surface(&mut material, unity, &mut textures);
    textures.extend(
        unity
            .texture("_BumpMap")
            .map(|map| (Slot::Normal, map.texture)),
    );
    textures.extend(
        unity
            .texture("_OcclusionMap")
            .map(|map| (Slot::Occlusion, map.texture)),
    );
    if unity.has_keyword("_EMISSION") {
        material.emissive = unity.color("_EmissionColor").map_or(Vec3::ZERO, linear);
        textures.extend(
            unity
                .texture("_EmissionMap")
                .map(|map| (Slot::Emissive, map.texture)),
        );
    }
    material.shading = Shading::Pbr(Pbr {
        metallic: match specular {
            true => 0.0,
            false => unity.float("_Metallic").unwrap_or(0.0),
        },
        roughness: (1.0 - unity.float("_Glossiness").unwrap_or(0.5)).clamp(0.0, 1.0),
        normal_scale: unity.float("_BumpScale").unwrap_or(1.0),
        occlusion_strength: unity.float("_OcclusionStrength").unwrap_or(1.0),
        ..Pbr::default()
    });
    Look { material, textures }
}

fn other(original: &Material, unity: &UnityMaterial) -> Look {
    let mut material = original.clone();
    let mut textures = Vec::new();
    surface(&mut material, unity, &mut textures);
    if let Some(map) = unity.texture("_BumpMap") {
        textures.push((Slot::Normal, map.texture));
        let scale = unity.float("_BumpScale").unwrap_or(1.0);
        match &mut material.shading {
            Shading::Pbr(pbr) => pbr.normal_scale = scale,
            Shading::Toon(toon) => toon.normal_scale = scale,
            Shading::Unlit(_) => {}
        }
    }
    Look { material, textures }
}

fn surface(material: &mut Material, unity: &UnityMaterial, textures: &mut Vec<(Slot, Guid)>) {
    material.base_color = BASE_COLORS
        .iter()
        .find_map(|name| unity.color(name))
        .map_or(Vec4::ONE, |colour| linear(colour).extend(colour.w));
    if let Some(main) = base_texture(unity) {
        textures.push((Slot::BaseColor, main.texture));
        material.uv_transform = UvTransform::from_unity(main.offset, main.scale);
    }
    material.alpha = alpha(unity);
    material.double_sided = unity.float("_Cull") == Some(CULL_OFF);
    material.emissive = Vec3::ZERO;
}

fn base_texture(unity: &UnityMaterial) -> Option<TexEnv> {
    BASE_TEXTURES.iter().find_map(|name| unity.texture(name))
}

fn blend_state(unity: &UnityMaterial) -> UnityBlending {
    let queue = unity.queue.unwrap_or_default();
    let blended = unity
        .float("_DstBlend")
        .is_some_and(|factor| factor != BLEND_ZERO)
        || unity.has_keyword("_ALPHABLEND_ON")
        || unity.has_keyword("_ALPHAPREMULTIPLY_ON");
    let masked = unity.has_keyword("_ALPHATEST_ON")
        || unity.is_on("_AlphaToMask")
        || (ALPHA_TEST_QUEUE..TRANSPARENT_QUEUE).contains(&queue);
    match (blended, masked) {
        (true, _) => UnityBlending::Transparent,
        (false, true) => UnityBlending::Cutout,
        (false, false) => UnityBlending::Opaque,
    }
}

fn strength_colour(unity: &UnityMaterial, name: &str) -> Vec3 {
    unity
        .color(name)
        .map_or(Vec3::ONE, |colour| linear(colour) * colour.w)
}

fn linear(colour: Vec4) -> Vec3 {
    let decode = |channel: f32| TransferFunction::CompoundPower24.decode(f64::from(channel)) as f32;
    Vec3::new(decode(colour.x), decode(colour.y), decode(colour.z))
}
