use std::collections::BTreeMap;

use glam::{Vec2, Vec3, Vec4};
use rikka_image::{Image as Raster, Png};
use rikka_model_core::Toon;
use rikka_rk3d::{
    AlphaMode, ElementRef, ImageFormat, LilToon, MatcapMode, Material, OutlineMode, Owner,
    PbrShading, Scope, Shaded, TextureSlot, TextureUse, ToonShading, UnlitShading,
};
use rikka_types::srgb;
use rikka_unity::{
    LILTOON_OUTLINE_METRES, UnityBlending, UnityGuid, UnityObject, UnityYaml, liltoon_shader,
    standard_shader, unity_yaml,
};

use super::UnityNeed;
use super::assets::{Arrangement, Assets, TextureOrigin};
use super::meta::{self, Sampling, TextureKind};

const MATERIAL: u32 = 21;
const MATERIAL_ID: i64 = 2_100_000;
const TEXTURE_ID: i64 = 2_800_000;
const SHADER_ID: i64 = 4_800_000;

const LILTOON_VERSION: f32 = 45.0;
const LILTOON_TRANSPARENT_QUEUE: i32 = 2460;
const LILTOON_BLEND_ADD: f32 = 1.0;
const LILTOON_BLEND_MULTIPLY: f32 = 3.0;

const CULL_OFF: f32 = 0.0;
const CULL_BACK: f32 = 2.0;
const BLEND_ONE: f32 = 1.0;
const BLEND_ZERO: f32 = 0.0;
const BLEND_ONE_MINUS_SOURCE: f32 = 10.0;
const CUTOUT_QUEUE: i32 = 2450;
const TRANSPARENT_QUEUE: i32 = 3000;

struct Env {
    texture: Option<UnityGuid>,
    offset: Vec2,
    scale: Vec2,
}

struct Look {
    shader: UnityYaml,
    keywords: Vec<String>,
    queue: Option<i32>,
    is_two_sided: bool,
    numbers: BTreeMap<String, f32>,
    colors: BTreeMap<String, Vec4>,
    textures: BTreeMap<String, Env>,
}

fn color(linear: Vec3, alpha: f32) -> Vec4 {
    linear.max(Vec3::ZERO).map(srgb::from_linear).extend(alpha)
}

fn number(numbers: &mut BTreeMap<String, f32>, name: &str, value: f32) {
    numbers.insert(name.to_owned(), value);
}

impl Assets<'_> {
    pub(super) fn material(&mut self, place: &ElementRef) -> Option<(String, UnityGuid)> {
        if let Some(known) = self.materials.get(place) {
            return Some(known.clone());
        }
        let Scope::Owner(owner) = &place.scope else {
            return None;
        };
        let document = self.document;
        let source = document.materials_of(owner)?.materials.get(&place.key)?;
        let guid = self.guid("material", &place.to_string());
        let name = self.files.unique(&source.name, place.key.as_str());
        let look = match (&source.targets.liltoon, &source.shading) {
            (Some(liltoon), _) => self.kept(owner, liltoon),
            (None, Shaded::Toon(toon)) => self.toon(owner, source, toon),
            (None, Shaded::Pbr(pbr)) => self.standard(owner, source, pbr),
            (None, Shaded::Unlit(unlit)) => self.unlit(owner, source, unlit),
        };
        let bytes = written(&name, &look).into_bytes();
        let file = format!("Materials/{name}.mat");
        self.add(guid, &file, meta::material(guid), bytes);
        self.materials.insert(place.clone(), (name.clone(), guid));
        Some((name, guid))
    }

    fn kept(&mut self, owner: &Owner, liltoon: &LilToon) -> Look {
        self.needs.insert(UnityNeed::LilToon);
        let textures = liltoon
            .textures
            .iter()
            .map(|(name, held)| {
                let kind = match name.as_str() {
                    held if held.contains("Bump") || held.contains("Normal") => TextureKind::Normal,
                    held if held.contains("Mask") => TextureKind::Data,
                    _ => TextureKind::Color,
                };
                let image = held.image.resolved(&Scope::Owner(owner.clone()));
                let sampling = Sampling {
                    wrap_u: held.wrap_u,
                    wrap_v: held.wrap_v,
                    filter: held.filter,
                };
                let env = Env {
                    texture: self.texture(image, kind, Arrangement::Kept, sampling),
                    offset: held.offset,
                    scale: held.scale,
                };
                (name.clone(), env)
            })
            .collect();
        let shader = u128::from_str_radix(&liltoon.shader, 16).map_or_else(
            |_| liltoon_shader(UnityBlending::Opaque, false),
            UnityGuid::new,
        );
        Look {
            shader: UnityYaml::imported(SHADER_ID, shader),
            keywords: liltoon.keywords.clone(),
            queue: liltoon.render_queue,
            is_two_sided: liltoon.numbers.get("_Cull") == Some(&CULL_OFF),
            numbers: liltoon.numbers.clone(),
            colors: liltoon.colors.clone(),
            textures,
        }
    }

    fn unlit(&mut self, owner: &Owner, source: &Material, unlit: &UnlitShading) -> Look {
        let flat = ToonShading::from(&Toon {
            shade_color: source.base_color.truncate(),
            transparent_depth_write: unlit.transparent_depth_write,
            render_order: unlit.render_order,
            surface: unlit.surface,
            ..Toon::default()
        });
        let mut look = self.toon(owner, source, &flat);
        number(&mut look.numbers, "_AsUnlit", 1.0);
        look
    }

    fn toon(&mut self, owner: &Owner, source: &Material, toon: &ToonShading) -> Look {
        self.needs.insert(UnityNeed::LilToon);
        let mut numbers = BTreeMap::new();
        let mut colors = BTreeMap::new();
        let mut textures = BTreeMap::new();
        let mut put = |name: &str, env: Option<Env>| {
            textures.extend(env.map(|env| (name.to_owned(), env)));
        };
        let mut set = |name: &str, value: f32| number(&mut numbers, name, value);

        let base = source.base_color.truncate();
        set("_lilToonVersion", LILTOON_VERSION);
        set(
            "_Cull",
            if source.double_sided {
                CULL_OFF
            } else {
                CULL_BACK
            },
        );
        set("_Cutoff", source.cutoff.unwrap_or(0.5));
        colors.insert("_Color".to_owned(), color(base, source.base_color.w));
        put(
            "_MainTex",
            self.env(owner, source, TextureSlot::BaseColor, TextureKind::Color),
        );

        let shade = Vec3::from_array(std::array::from_fn(|channel| {
            match base[channel] > f32::EPSILON {
                true => (toon.shade_color[channel] / base[channel]).clamp(0.0, 1.0),
                false => 1.0,
            }
        }));
        set("_UseShadow", 1.0);
        set("_ShadowStrength", 1.0);
        set(
            "_ShadowBorder",
            ((1.0 - toon.shading_shift) / 2.0).clamp(0.0, 1.0),
        );
        set("_ShadowBlur", (1.0 - toon.shading_toony).clamp(0.0, 1.0));
        colors.insert("_ShadowColor".to_owned(), color(shade, 1.0));
        colors.insert("_Shadow2ndColor".to_owned(), Vec4::ZERO);
        let has_own_shade = source
            .textures
            .get(&TextureSlot::Shade)
            .is_some_and(|shade| {
                let base = source.textures.get(&TextureSlot::BaseColor);
                base.is_none_or(|base| base.image != shade.image)
            });
        if has_own_shade {
            put(
                "_ShadowColorTex",
                self.env(owner, source, TextureSlot::Shade, TextureKind::Color),
            );
        }

        if source.textures.contains_key(&TextureSlot::Normal) {
            set("_UseBumpMap", 1.0);
            set("_BumpScale", toon.normal_scale);
            put(
                "_BumpMap",
                self.env(owner, source, TextureSlot::Normal, TextureKind::Normal),
            );
        }
        if source.emissive != Vec3::ZERO {
            set("_UseEmission", 1.0);
            colors.insert("_EmissionColor".to_owned(), color(source.emissive, 1.0));
            put(
                "_EmissionMap",
                self.env(owner, source, TextureSlot::Emissive, TextureKind::Color),
            );
        }
        if source.textures.contains_key(&TextureSlot::Matcap) {
            set("_UseMatCap", 1.0);
            set(
                "_MatCapBlendMode",
                match toon.matcap_mode {
                    MatcapMode::Add => LILTOON_BLEND_ADD,
                    MatcapMode::Multiply => LILTOON_BLEND_MULTIPLY,
                },
            );
            colors.insert("_MatCapColor".to_owned(), color(toon.matcap_color, 1.0));
            put(
                "_MatCapTex",
                self.env(owner, source, TextureSlot::Matcap, TextureKind::Color),
            );
        }
        if toon.rim_color != Vec3::ZERO {
            set("_UseRim", 1.0);
            set("_RimFresnelPower", toon.rim_fresnel_power.clamp(0.01, 50.0));
            set("_RimBorder", (0.5 - toon.rim_lift / 2.0).clamp(0.0, 1.0));
            set("_RimBlur", 1.0);
            set("_RimEnableLighting", toon.rim_lighting_mix.clamp(0.0, 1.0));
            colors.insert("_RimColor".to_owned(), color(toon.rim_color, 1.0));
            put(
                "_RimColorTex",
                self.env(owner, source, TextureSlot::Rim, TextureKind::Color),
            );
        }

        let is_outlined = toon.outline.mode != OutlineMode::None && toon.outline.width > 0.0;
        if is_outlined {
            set(
                "_OutlineWidth",
                (toon.outline.width / LILTOON_OUTLINE_METRES).clamp(0.0, 1.0),
            );
            set(
                "_OutlineEnableLighting",
                toon.outline.lighting_mix.clamp(0.0, 1.0),
            );
            set("_OutlineCull", 1.0);
            colors.insert(
                "_OutlineColor".to_owned(),
                color(toon.outline.color, toon.outline.opacity),
            );
            put(
                "_OutlineWidthMask",
                self.env(owner, source, TextureSlot::OutlineWidth, TextureKind::Data),
            );
        }
        let (mode, queue) = match source.alpha {
            AlphaMode::Opaque => (UnityBlending::Opaque, None),
            AlphaMode::Mask => {
                set("_AlphaToMask", 1.0);
                (UnityBlending::Cutout, None)
            }
            AlphaMode::Blend => {
                for prefix in ["", "Outline"] {
                    set(&format!("_{prefix}SrcBlend"), BLEND_ONE);
                    set(&format!("_{prefix}DstBlend"), BLEND_ONE_MINUS_SOURCE);
                }
                set("_ZWrite", f32::from(u8::from(toon.transparent_depth_write)));
                let queue = LILTOON_TRANSPARENT_QUEUE + toon.render_order;
                (UnityBlending::Transparent, Some(queue))
            }
        };
        set("_TransparentMode", mode.liltoon_mode() as f32);
        Look {
            shader: UnityYaml::imported(SHADER_ID, liltoon_shader(mode, is_outlined)),
            keywords: Vec::new(),
            queue,
            is_two_sided: source.double_sided,
            numbers,
            colors,
            textures,
        }
    }

    fn standard(&mut self, owner: &Owner, source: &Material, pbr: &PbrShading) -> Look {
        let mut numbers = BTreeMap::new();
        let mut colors = BTreeMap::new();
        let mut textures = BTreeMap::new();
        let mut keywords = Vec::new();
        let mut put = |name: &str, env: Option<Env>| {
            let is_held = env.is_some();
            textures.extend(env.map(|env| (name.to_owned(), env)));
            is_held
        };
        let mut set = |name: &str, value: f32| number(&mut numbers, name, value);
        colors.insert(
            "_Color".to_owned(),
            color(source.base_color.truncate(), source.base_color.w),
        );
        put(
            "_MainTex",
            self.env(owner, source, TextureSlot::BaseColor, TextureKind::Color),
        );
        set("_Metallic", pbr.metallic);
        set("_Glossiness", 1.0 - pbr.roughness);
        set("_GlossMapScale", 1.0);
        let gloss = Arrangement::gloss(pbr.metallic, pbr.roughness);
        let gloss = self.rearranged(owner, source, TextureSlot::MetallicRoughness, gloss);
        if put("_MetallicGlossMap", gloss) {
            keywords.push("_METALLICGLOSSMAP".to_owned());
        }
        set("_BumpScale", pbr.normal_scale);
        let normal = self.env(owner, source, TextureSlot::Normal, TextureKind::Normal);
        if put("_BumpMap", normal) {
            keywords.push("_NORMALMAP".to_owned());
        }
        set("_OcclusionStrength", pbr.occlusion_strength);
        let occlusion = Arrangement::Occlusion;
        put(
            "_OcclusionMap",
            self.rearranged(owner, source, TextureSlot::Occlusion, occlusion),
        );
        if source.emissive != Vec3::ZERO {
            keywords.push("_EMISSION".to_owned());
            colors.insert("_EmissionColor".to_owned(), color(source.emissive, 1.0));
            put(
                "_EmissionMap",
                self.env(owner, source, TextureSlot::Emissive, TextureKind::Color),
            );
        }
        let (mode, blends, depth, queue) = match source.alpha {
            AlphaMode::Opaque => (0.0, [BLEND_ONE, BLEND_ZERO], 1.0, None),
            AlphaMode::Mask => {
                keywords.push("_ALPHATEST_ON".to_owned());
                (1.0, [BLEND_ONE, BLEND_ZERO], 1.0, Some(CUTOUT_QUEUE))
            }
            AlphaMode::Blend => {
                keywords.push("_ALPHAPREMULTIPLY_ON".to_owned());
                let blends = [BLEND_ONE, BLEND_ONE_MINUS_SOURCE];
                (3.0, blends, 0.0, Some(TRANSPARENT_QUEUE))
            }
        };
        set("_Mode", mode);
        set("_SrcBlend", blends[0]);
        set("_DstBlend", blends[1]);
        set("_ZWrite", depth);
        set("_Cutoff", source.cutoff.unwrap_or(0.5));
        if source.double_sided {
            self.lose(format!(
                "\"{}\" shows both sides, which the standard shader of Unity cannot",
                source.name
            ));
        }
        Look {
            shader: standard_shader(),
            keywords,
            queue,
            is_two_sided: false,
            numbers,
            colors,
            textures,
        }
    }

    fn env(
        &mut self,
        owner: &Owner,
        source: &Material,
        slot: TextureSlot,
        kind: TextureKind,
    ) -> Option<Env> {
        let held = source.textures.get(&slot)?;
        if held.rotation != 0.0 {
            self.lose(format!(
                "\"{}\" turns a texture, which Unity cannot",
                source.name
            ));
        }
        let image = held.image.resolved(&Scope::Owner(owner.clone()));
        Some(Env {
            texture: self.texture(image, kind, Arrangement::Kept, sampling(held)),
            offset: held.offset,
            scale: held.scale,
        })
    }

    fn rearranged(
        &mut self,
        owner: &Owner,
        source: &Material,
        slot: TextureSlot,
        arrangement: Arrangement,
    ) -> Option<Env> {
        let held = source.textures.get(&slot)?;
        let image = held.image.resolved(&Scope::Owner(owner.clone()));
        let texture = self.texture(image, TextureKind::Data, arrangement, sampling(held))?;
        Some(Env {
            texture: Some(texture),
            offset: held.offset,
            scale: held.scale,
        })
    }

    fn texture(
        &mut self,
        image: ElementRef,
        kind: TextureKind,
        arrangement: Arrangement,
        sampling: Sampling,
    ) -> Option<UnityGuid> {
        let origin = TextureOrigin {
            image,
            kind,
            arrangement,
            sampling,
        };
        if let Some(known) = self.textures.get(&origin) {
            return *known;
        }
        let made = self.write_texture(&origin);
        self.textures.insert(origin, made);
        made
    }

    fn write_texture(&mut self, origin: &TextureOrigin) -> Option<UnityGuid> {
        let Scope::Owner(owner) = &origin.image.scope else {
            return None;
        };
        let document = self.document;
        let source = document
            .materials_of(owner)?
            .images
            .get(&origin.image.key)?;
        let is_readable = !matches!(source.format, ImageFormat::Webp | ImageFormat::Ktx2);
        let made = match origin.arrangement {
            Arrangement::Kept if is_readable => {
                let size = rikka_image::read(&source.bytes[..])
                    .probe()
                    .map_or((0, 0), |info| info.dimensions());
                Ok((source.bytes.to_vec(), source.format.extension(), size))
            }
            arrangement => repainted(&source.bytes, arrangement),
        };
        let (bytes, extension, size) = match made {
            Ok(made) => made,
            Err(error) => {
                self.lose(format!("image \"{}\" was left out: {error}", source.name));
                return None;
            }
        };
        let arrangement = origin.arrangement.name();
        let known = self.textures.keys();
        let what = match known.filter(|known| known.is_variant_of(origin)).count() {
            0 => format!("{} {arrangement}", origin.image),
            variant => format!("{} {arrangement} {variant}", origin.image),
        };
        let guid = self.guid(origin.kind.name(), &what);
        let stem = source
            .name
            .rsplit_once('.')
            .map_or(&source.name[..], |(stem, _)| stem);
        let wanted = match arrangement {
            "" => stem.to_owned(),
            arrangement => format!("{stem}_{arrangement}"),
        };
        let name = self.files.unique(&wanted, origin.image.key.as_str());
        let meta = meta::texture(guid, origin.kind, origin.sampling, size);
        self.add(guid, &format!("Textures/{name}.{extension}"), meta, bytes);
        Some(guid)
    }
}

fn sampling(held: &TextureUse) -> Sampling {
    Sampling {
        wrap_u: held.wrap_u,
        wrap_v: held.wrap_v,
        filter: held.filter,
    }
}

type Encoded = (Vec<u8>, &'static str, (u32, u32));

fn repainted(bytes: &[u8], arrangement: Arrangement) -> rikka_image::Result<Encoded> {
    let decoded = Raster::from_bytes(bytes)?;
    let size = decoded.dimensions();
    let mut pixels = decoded.into_rgba8();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        *pixel = arrangement.arranged(*pixel);
    }
    let made = Raster::from_rgba8(size.0, size.1, pixels)?;
    Ok((made.encode(Png)?, "png", size))
}

fn written(name: &str, look: &Look) -> String {
    let textures = look.textures.iter().map(|(name, env)| {
        let texture = match env.texture {
            Some(guid) => UnityYaml::imported(TEXTURE_ID, guid),
            None => UnityYaml::object(0),
        };
        let env = UnityYaml::fields([
            ("m_Texture", texture),
            ("m_Scale", env.scale.into()),
            ("m_Offset", env.offset.into()),
        ]);
        UnityYaml::fields([(name.clone(), env)])
    });
    let numbers = look
        .numbers
        .iter()
        .map(|(name, value)| UnityYaml::fields([(name.clone(), (*value).into())]));
    let colors = look
        .colors
        .iter()
        .map(|(name, value)| UnityYaml::fields([(name.clone(), (*value).into())]));
    let saved = UnityYaml::fields([
        ("serializedVersion", 3.into()),
        ("m_TexEnvs", UnityYaml::items(textures)),
        ("m_Ints", UnityYaml::Items(Vec::new())),
        ("m_Floats", UnityYaml::items(numbers)),
        ("m_Colors", UnityYaml::items(colors)),
    ]);
    let keywords = look.keywords.iter().map(|word| word.as_str().into());
    let material = UnityObject::new(MATERIAL, "Material", MATERIAL_ID)
        .field("serializedVersion", 8)
        .field("m_ObjectHideFlags", 0)
        .field("m_CorrespondingSourceObject", UnityYaml::object(0))
        .field("m_PrefabInstance", UnityYaml::object(0))
        .field("m_PrefabAsset", UnityYaml::object(0))
        .field("m_Name", name)
        .field("m_Shader", look.shader.clone())
        .field("m_Parent", UnityYaml::object(0))
        .field("m_ModifiedSerializedProperties", 0)
        .field("m_ValidKeywords", UnityYaml::items(keywords))
        .field("m_InvalidKeywords", UnityYaml::Items(Vec::new()))
        .field("m_LightmapFlags", 4)
        .field("m_EnableInstancingVariants", 0)
        .field("m_DoubleSidedGI", look.is_two_sided)
        .field("m_CustomRenderQueue", look.queue.unwrap_or(-1))
        .field("stringTagMap", UnityYaml::Fields(Vec::new()))
        .field("disabledShaderPasses", UnityYaml::Items(Vec::new()))
        .field("m_LockedProperties", "")
        .field("m_SavedProperties", saved)
        .field("m_BuildTextureStacks", UnityYaml::Items(Vec::new()));
    unity_yaml([&material])
}
