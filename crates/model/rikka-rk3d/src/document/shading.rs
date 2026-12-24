use glam::{Vec3, Vec4};
use rikka_model_core::{
    Anisotropy, Coat, Iridescence, MatcapBlend, Outline, OutlineWidth, Pbr, Shading, Sheen,
    Specular, Subsurface, Toon, ToonFlavor, ToonTints, Transmission, Unlit,
};

use super::{
    AlphaMode, MatcapMode, Material, MaterialTargets, Names, OutlineMode, Outlined, PbrShading,
    Shaded, ToonKind, ToonShading, UnlitShading,
};

impl Material {
    /// A white opaque material.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Material {
        Material {
            name: name.into(),
            names: Names::new(),
            base_color: Vec4::ONE,
            emissive: Vec3::ZERO,
            alpha: AlphaMode::Opaque,
            cutoff: None,
            double_sided: false,
            casts_shadow: true,
            receives_shadow: true,
            shading: Shaded::Pbr(PbrShading::from(&Pbr {
                metallic: 0.0,
                ..Pbr::default()
            })),
            textures: std::collections::BTreeMap::new(),
            paint: None,
            targets: MaterialTargets::default(),
        }
    }
}

impl From<&Shading> for Shaded {
    fn from(shading: &Shading) -> Shaded {
        match shading {
            Shading::Pbr(pbr) => Shaded::Pbr(PbrShading::from(pbr)),
            Shading::Toon(toon) => Shaded::Toon(ToonShading::from(toon)),
            Shading::Unlit(unlit) => Shaded::Unlit(UnlitShading::from(unlit)),
        }
    }
}

impl From<&Shaded> for Shading {
    fn from(shaded: &Shaded) -> Shading {
        match shaded {
            Shaded::Pbr(pbr) => Shading::Pbr(Pbr::from(pbr)),
            Shaded::Toon(toon) => Shading::Toon(Toon::from(toon)),
            Shaded::Unlit(unlit) => Shading::Unlit(Unlit::from(unlit)),
        }
    }
}

impl From<&Unlit> for UnlitShading {
    fn from(unlit: &Unlit) -> UnlitShading {
        UnlitShading {
            transparent_depth_write: unlit.transparent_depth_write,
            render_order: unlit.render_order,
            surface: unlit.surface,
        }
    }
}

impl From<&UnlitShading> for Unlit {
    fn from(shading: &UnlitShading) -> Unlit {
        Unlit {
            transparent_depth_write: shading.transparent_depth_write,
            render_order: shading.render_order,
            surface: shading.surface,
        }
    }
}

impl From<&Pbr> for PbrShading {
    fn from(pbr: &Pbr) -> PbrShading {
        PbrShading {
            metallic: pbr.metallic,
            roughness: pbr.roughness,
            normal_scale: pbr.normal_scale,
            occlusion_strength: pbr.occlusion_strength,
            diffuse_roughness: pbr.diffuse_roughness,
            thin_walled: pbr.thin_walled,
            specular_weight: pbr.specular.weight,
            specular_color: pbr.specular.color,
            specular_ior: pbr.specular.ior,
            anisotropy_strength: pbr.anisotropy.strength,
            anisotropy_rotation: pbr.anisotropy.rotation,
            coat_weight: pbr.coat.weight,
            coat_roughness: pbr.coat.roughness,
            coat_color: pbr.coat.color,
            coat_ior: pbr.coat.ior,
            coat_normal_scale: pbr.coat.normal_scale,
            coat_darkening: pbr.coat.darkening,
            sheen_weight: pbr.sheen.weight,
            sheen_color: pbr.sheen.color,
            sheen_roughness: pbr.sheen.roughness,
            transmission_weight: pbr.transmission.weight,
            transmission_thickness: pbr.transmission.thickness,
            attenuation_color: pbr.transmission.attenuation_color,
            attenuation_distance: Some(pbr.transmission.attenuation_distance)
                .filter(|distance| distance.is_finite()),
            dispersion: pbr.transmission.dispersion,
            subsurface_weight: pbr.subsurface.weight,
            subsurface_color: pbr.subsurface.color,
            subsurface_radius: pbr.subsurface.radius,
            subsurface_anisotropy: pbr.subsurface.anisotropy,
            iridescence_weight: pbr.iridescence.weight,
            iridescence_ior: pbr.iridescence.ior,
            iridescence_thickness_min: pbr.iridescence.thickness_min,
            iridescence_thickness_max: pbr.iridescence.thickness_max,
        }
    }
}

impl From<&PbrShading> for Pbr {
    fn from(shading: &PbrShading) -> Pbr {
        Pbr {
            metallic: shading.metallic,
            roughness: shading.roughness,
            normal_scale: shading.normal_scale,
            occlusion_strength: shading.occlusion_strength,
            diffuse_roughness: shading.diffuse_roughness,
            thin_walled: shading.thin_walled,
            specular: Specular {
                weight: shading.specular_weight,
                color: shading.specular_color,
                ior: shading.specular_ior,
            },
            anisotropy: Anisotropy {
                strength: shading.anisotropy_strength,
                rotation: shading.anisotropy_rotation,
            },
            coat: Coat {
                weight: shading.coat_weight,
                roughness: shading.coat_roughness,
                color: shading.coat_color,
                ior: shading.coat_ior,
                normal_scale: shading.coat_normal_scale,
                darkening: shading.coat_darkening,
            },
            sheen: Sheen {
                weight: shading.sheen_weight,
                color: shading.sheen_color,
                roughness: shading.sheen_roughness,
            },
            transmission: Transmission {
                weight: shading.transmission_weight,
                thickness: shading.transmission_thickness,
                attenuation_color: shading.attenuation_color,
                attenuation_distance: shading.attenuation_distance.unwrap_or(f32::INFINITY),
                dispersion: shading.dispersion,
            },
            subsurface: Subsurface {
                weight: shading.subsurface_weight,
                color: shading.subsurface_color,
                radius: shading.subsurface_radius,
                anisotropy: shading.subsurface_anisotropy,
            },
            iridescence: Iridescence {
                weight: shading.iridescence_weight,
                ior: shading.iridescence_ior,
                thickness_min: shading.iridescence_thickness_min,
                thickness_max: shading.iridescence_thickness_max,
            },
        }
    }
}

impl From<&Toon> for ToonShading {
    fn from(toon: &Toon) -> ToonShading {
        ToonShading {
            flavor: match toon.flavor {
                ToonFlavor::MToon => ToonKind::Mtoon,
                ToonFlavor::Mmd => ToonKind::Mmd,
            },
            shade_color: toon.shade_color,
            shading_shift: toon.shading_shift,
            shading_shift_scale: toon.shading_shift_scale,
            shading_toony: toon.shading_toony,
            gi_equalization: toon.gi_equalization,
            normal_scale: toon.normal_scale,
            matcap_color: toon.matcap_color,
            matcap_mode: match toon.matcap_blend {
                MatcapBlend::Add => MatcapMode::Add,
                MatcapBlend::Multiply => MatcapMode::Multiply,
            },
            rim_color: toon.rim_color,
            rim_fresnel_power: toon.rim_fresnel_power,
            rim_lift: toon.rim_lift,
            rim_lighting_mix: toon.rim_lighting_mix,
            outline: Outlined {
                mode: match toon.outline.width {
                    OutlineWidth::None => OutlineMode::None,
                    OutlineWidth::World(_) => OutlineMode::World,
                    OutlineWidth::Screen(_) => OutlineMode::Screen,
                },
                width: toon.outline.width.width(),
                color: toon.outline.color,
                opacity: toon.outline.opacity,
                lighting_mix: toon.outline.lighting_mix,
            },
            scroll: toon.scroll,
            spin: toon.spin,
            transparent_depth_write: toon.transparent_depth_write,
            render_order: toon.render_order,
            surface: toon.surface,
            specular: toon.specular,
            specular_power: toon.specular_power,
            ambient: toon.ambient,
        }
    }
}

impl From<&ToonShading> for Toon {
    fn from(shading: &ToonShading) -> Toon {
        Toon {
            flavor: match shading.flavor {
                ToonKind::Mtoon => ToonFlavor::MToon,
                ToonKind::Mmd => ToonFlavor::Mmd,
            },
            shade_color: shading.shade_color,
            shading_shift: shading.shading_shift,
            shading_shift_scale: shading.shading_shift_scale,
            shading_toony: shading.shading_toony,
            gi_equalization: shading.gi_equalization,
            normal_scale: shading.normal_scale,
            matcap_color: shading.matcap_color,
            matcap_blend: match shading.matcap_mode {
                MatcapMode::Add => MatcapBlend::Add,
                MatcapMode::Multiply => MatcapBlend::Multiply,
            },
            rim_color: shading.rim_color,
            rim_fresnel_power: shading.rim_fresnel_power,
            rim_lift: shading.rim_lift,
            rim_lighting_mix: shading.rim_lighting_mix,
            outline: Outline {
                width: match shading.outline.mode {
                    OutlineMode::None => OutlineWidth::None,
                    OutlineMode::World => OutlineWidth::World(shading.outline.width),
                    OutlineMode::Screen => OutlineWidth::Screen(shading.outline.width),
                },
                color: shading.outline.color,
                opacity: shading.outline.opacity,
                lighting_mix: shading.outline.lighting_mix,
            },
            scroll: shading.scroll,
            spin: shading.spin,
            transparent_depth_write: shading.transparent_depth_write,
            render_order: shading.render_order,
            surface: shading.surface,
            specular: shading.specular,
            specular_power: shading.specular_power,
            ambient: shading.ambient,
            tints: ToonTints::default(),
        }
    }
}
