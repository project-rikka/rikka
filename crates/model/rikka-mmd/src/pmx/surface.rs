use rikka_model_core::glam::{Vec3, Vec4};

use rikka_model_core::TextureId;
use rikka_model_core::{
    Alpha, MatcapBlend, Material, Outline, OutlineWidth, Shading, TextureTint, Toon, ToonFlavor,
    ToonSurface, ToonTints,
};

use super::super::EDGE_SCREEN_WIDTH;
use super::color::to_linear;
use super::document::{
    PmxBlend, PmxMaterial, PmxMaterialFlags, PmxMaterialOffset, PmxSphereMode, PmxToon,
};
use super::shared_toon::{self, SHARED_TOONS};

const LIGHT: f32 = 154.0 / 255.0;
const STEP_TOONY: f32 = 0.95;
const LEAST_SPECULAR_POWER: f32 = 0.1;
const SHADOWLESS_ALPHA: f32 = 0.98;

pub(crate) struct SurfaceTextures<'a> {
    pub pictures: &'a [Option<TextureId>],
    pub names: &'a [String],
    pub ramps: &'a [Option<TextureId>],
    pub shared_ramps: &'a [Option<TextureId>; SHARED_TOONS],
}

impl SurfaceTextures<'_> {
    fn picture(&self, index: Option<usize>) -> Option<TextureId> {
        index.and_then(|index| self.pictures.get(index).copied().flatten())
    }

    fn name(&self, index: Option<usize>) -> Option<&str> {
        index.and_then(|index| self.names.get(index).map(String::as_str))
    }

    fn ramp(&self, toon: PmxToon) -> Option<TextureId> {
        match toon {
            PmxToon::Texture(index) => {
                index.and_then(|index| self.ramps.get(index).copied().flatten())
            }
            PmxToon::Shared(index) => self.shared_ramps.get(usize::from(index)).copied().flatten(),
        }
    }
}

pub(crate) fn material_of(
    pmx_material: &PmxMaterial,
    order: i32,
    textures: &SurfaceTextures<'_>,
) -> Material {
    let picture = textures.picture(pmx_material.texture);
    let mut material = Material::new(pmx_material.name.clone())
        .alpha(Alpha::Blend)
        .shading(Shading::Toon(Toon {
            flavor: ToonFlavor::Mmd,
            shading_toony: STEP_TOONY,
            transparent_depth_write: true,
            render_order: order,
            surface: ToonSurface::classify(
                &format!("{} {}", pmx_material.name, pmx_material.english_name),
                textures.name(pmx_material.texture),
            ),
            ..Toon::default()
        }));
    material.receives_shadow = pmx_material.flags.has(PmxMaterialFlags::RECEIVES_SHADOW);
    material.textures.base_color = picture;
    material.textures.shade = picture;
    material.textures.shading_ramp = textures.ramp(pmx_material.toon);
    let sphere = textures.picture(pmx_material.sphere);
    let blend = match pmx_material.sphere_mode {
        PmxSphereMode::Add => Some(MatcapBlend::Add),
        PmxSphereMode::Multiply => Some(MatcapBlend::Multiply),
        PmxSphereMode::SubTexture => {
            material.textures.detail = sphere;
            None
        }
        PmxSphereMode::None => None,
    };
    if let Some(blend) = blend
        && sphere.is_some()
    {
        material.textures.matcap = sphere;
        if let Shading::Toon(toon) = &mut material.shading {
            toon.matcap_blend = blend;
        }
    }
    paint(pmx_material, &Retouch::default(), &mut material);
    material
}

#[derive(Clone, Copy, Debug)]
struct Factors {
    diffuse: Vec4,
    specular: Vec3,
    specular_power: f32,
    ambient: Vec3,
    edge_color: Vec4,
    edge_size: f32,
    texture: Vec4,
    sphere: Vec4,
    toon: Vec4,
}

impl Factors {
    fn splat(value: f32) -> Self {
        Self {
            diffuse: Vec4::splat(value),
            specular: Vec3::splat(value),
            specular_power: value,
            ambient: Vec3::splat(value),
            edge_color: Vec4::splat(value),
            edge_size: value,
            texture: Vec4::splat(value),
            sphere: Vec4::splat(value),
            toon: Vec4::splat(value),
        }
    }

    fn of_material(material: &PmxMaterial) -> Self {
        Self {
            diffuse: material.diffuse,
            specular: material.specular,
            specular_power: material.specular_power,
            ambient: material.ambient,
            edge_color: material.edge_color,
            edge_size: material.edge_size,
            ..Self::splat(1.0)
        }
    }

    fn of_offset(offset: &PmxMaterialOffset) -> Self {
        Self {
            diffuse: offset.diffuse,
            specular: offset.specular,
            specular_power: offset.specular_power,
            ambient: offset.ambient,
            edge_color: offset.edge_color,
            edge_size: offset.edge_size,
            texture: offset.texture_tint,
            sphere: offset.sphere_tint,
            toon: offset.toon_tint,
        }
    }

    fn combined(self, by: Self, combine: impl Fn(Vec4, Vec4) -> Vec4) -> Self {
        let highlight = combine(
            self.specular.extend(self.specular_power),
            by.specular.extend(by.specular_power),
        );
        let shade = combine(
            self.ambient.extend(self.edge_size),
            by.ambient.extend(by.edge_size),
        );
        Self {
            diffuse: combine(self.diffuse, by.diffuse),
            specular: highlight.truncate(),
            specular_power: highlight.w,
            ambient: shade.truncate(),
            edge_color: combine(self.edge_color, by.edge_color),
            edge_size: shade.w,
            texture: combine(self.texture, by.texture),
            sphere: combine(self.sphere, by.sphere),
            toon: combine(self.toon, by.toon),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Retouch {
    multiply: Factors,
    add: Factors,
}

impl Default for Retouch {
    fn default() -> Self {
        Self {
            multiply: Factors::splat(1.0),
            add: Factors::splat(0.0),
        }
    }
}

impl Retouch {
    pub(crate) fn blend(&mut self, offset: &PmxMaterialOffset, weight: f32) {
        let by = Factors::of_offset(offset);
        match offset.blend {
            PmxBlend::Multiply => {
                self.multiply = self.multiply.combined(by, |held, by| {
                    held * (Vec4::ONE + (by - Vec4::ONE) * weight)
                });
            }
            PmxBlend::Add => {
                self.add = self.add.combined(by, |held, by| held + by * weight);
            }
        }
    }

    fn applied(&self, own: Factors) -> Factors {
        own.combined(self.multiply, |own, by| own * by)
            .combined(self.add, |own, by| own + by)
    }

    fn tints(&self, material: &Material) -> ToonTints {
        let textures = &material.textures;
        let faded = |present: Option<TextureId>, pick: fn(&Factors) -> Vec4, towards: f32| {
            let Some(_) = present else {
                return TextureTint::default();
            };
            let (multiply, add) = (pick(&self.multiply), pick(&self.add));
            let share = multiply.w + add.w;
            TextureTint {
                multiply: multiply.truncate() * share,
                add: add.truncate() * share + Vec3::splat(towards * (1.0 - share)),
            }
        };
        let without_sphere = match material.shading {
            Shading::Toon(toon) if toon.matcap_blend == MatcapBlend::Add => 0.0,
            _ => 1.0,
        };
        ToonTints {
            base_color: faded(textures.base_color, |factors| factors.texture, 1.0),
            detail: faded(textures.detail, |factors| factors.sphere, 1.0),
            matcap: faded(textures.matcap, |factors| factors.sphere, without_sphere),
            shading_ramp: TextureTint {
                multiply: self.multiply.toon.truncate(),
                add: self.add.toon.truncate(),
            },
        }
    }
}

pub(crate) fn paint(pmx_material: &PmxMaterial, retouch: &Retouch, material: &mut Material) {
    let look = retouch.applied(Factors::of_material(pmx_material));
    let tints = retouch.tints(material);
    let flags = pmx_material.flags;
    let ambient = look.ambient.clamp(Vec3::ZERO, Vec3::ONE);
    let lit = (look.diffuse.truncate() * LIGHT + look.ambient).clamp(Vec3::ZERO, Vec3::ONE);
    material.base_color = to_linear(lit).extend(look.diffuse.w.clamp(0.0, 1.0));
    material.double_sided = look.diffuse.w < 1.0 || flags.has(PmxMaterialFlags::DOUBLE_SIDED);
    material.casts_shadow = flags.has(PmxMaterialFlags::CASTS_SHADOW)
        && look.edge_color.w > 0.0
        && look.diffuse.w != SHADOWLESS_ALPHA;
    let Shading::Toon(toon) = &mut material.shading else {
        return;
    };
    toon.tints = tints;
    toon.shade_color = to_linear(lit * shadow_of(pmx_material.toon));
    toon.specular = look.specular.clamp(Vec3::ZERO, Vec3::ONE);
    toon.specular_power = match look.specular_power == 0.0 {
        true => LEAST_SPECULAR_POWER,
        false => look.specular_power.max(0.0),
    };
    toon.ambient = to_linear(ambient);
    toon.outline = match flags.has(PmxMaterialFlags::OUTLINE) {
        true => Outline {
            width: OutlineWidth::Screen(look.edge_size.max(0.0) * EDGE_SCREEN_WIDTH),
            color: to_linear(look.edge_color.truncate().clamp(Vec3::ZERO, Vec3::ONE)),
            opacity: look.edge_color.w.clamp(0.0, 1.0),
            lighting_mix: 0.0,
        },
        false => Outline::default(),
    };
}

fn shadow_of(toon: PmxToon) -> Vec3 {
    match toon {
        PmxToon::Texture(_) => Vec3::ONE,
        PmxToon::Shared(index) => shared_toon::shadow(usize::from(index))
            .map_or(Vec3::ONE, |color| {
                Vec3::from_array(color.map(f32::from)) / 255.0
            }),
    }
}
