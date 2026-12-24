use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use glam::{Vec2, Vec3};
use rikka_model_core::{OutlineWidth, Shading, Toon};
use rikka_rk3d::{
    AlphaMode, ElementRef, Filtering, Image, ImageFormat, Key, MatcapMode, Material, OutlineMode,
    Owner, PbrShading, Scope, Shaded, TextureSlot, TextureUse, ToonShading, Wrapping,
};
use serde::Deserialize;

use crate::Told;
use crate::bench::{Bench, listed};
use crate::step::Act;
use crate::value::{Hue, words};

const OUTLINE: f32 = 0.0008;

/// A white cel-shaded material with a thin outline.
pub(crate) fn fresh(name: &str) -> Material {
    let toon = Toon {
        shade_color: Vec3::new(0.62, 0.56, 0.66),
        shading_shift: -0.05,
        outline: rikka_model_core::Outline {
            width: OutlineWidth::World(OUTLINE),
            color: Vec3::new(0.05, 0.03, 0.04),
            lighting_mix: 0.5,
            ..rikka_model_core::Outline::default()
        },
        ..Toon::default()
    };
    Material {
        shading: Shaded::from(&Shading::Toon(toon)),
        ..Material::new(name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Style {
    Toon,
    Pbr,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TextureAt {
    image: String,
    uv: Option<Key>,
    offset: Option<Vec2>,
    scale: Option<Vec2>,
    rotation: Option<f32>,
    wrap: Option<Wrapping>,
    filter: Option<Filtering>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct SetMaterial {
    material: String,
    owner: Option<Key>,
    name: Option<String>,
    style: Option<Style>,
    color: Option<Hue>,
    shade: Option<Hue>,
    emissive: Option<Hue>,
    alpha: Option<AlphaMode>,
    cutoff: Option<f32>,
    double_sided: Option<bool>,
    metallic: Option<f32>,
    roughness: Option<f32>,
    toony: Option<f32>,
    shift: Option<f32>,
    outline: Option<f32>,
    outline_color: Option<Hue>,
    rim: Option<Hue>,
    rim_power: Option<f32>,
    matcap: Option<MatcapMode>,
    textures: Option<BTreeMap<TextureSlot, Option<TextureAt>>>,
}

impl SetMaterial {
    fn owner(&self) -> Owner {
        self.owner.clone().map_or(Owner::Body, Owner::from)
    }

    fn toon(&self, toon: &mut ToonShading) {
        if let Some(shade) = self.shade {
            toon.shade_color = shade.light().truncate();
        }
        toon.shading_toony = self.toony.unwrap_or(toon.shading_toony);
        toon.shading_shift = self.shift.unwrap_or(toon.shading_shift);
        if let Some(width) = self.outline {
            toon.outline.width = width.max(0.0);
            toon.outline.mode = match width > 0.0 {
                true => OutlineMode::World,
                false => OutlineMode::None,
            };
        }
        if let Some(color) = self.outline_color {
            toon.outline.color = color.light().truncate();
        }
        if let Some(rim) = self.rim {
            toon.rim_color = rim.light().truncate();
        }
        toon.rim_fresnel_power = self.rim_power.unwrap_or(toon.rim_fresnel_power);
        toon.matcap_mode = self.matcap.unwrap_or(toon.matcap_mode);
    }
}

impl Act for SetMaterial {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let reference = bench.material(&self.owner(), &self.material)?;
        let Scope::Owner(owner) = reference.scope.clone() else {
            return Err(format!("{reference} is no material"));
        };
        let mut textures = Vec::new();
        for (slot, asked) in self.textures.iter().flatten() {
            let Some(asked) = asked else {
                textures.push((*slot, None));
                continue;
            };
            let image = ElementRef::named(&asked.image, &owner).map_err(words)?;
            if !bench
                .document
                .has_element(rikka_rk3d::ElementNames::Image, &image)
            {
                return Err(format!("there is no image {image}; add it with image.add"));
            }
            let mut texture = TextureUse::new(image);
            texture.uv.clone_from(&asked.uv);
            texture.offset = asked.offset.unwrap_or(texture.offset);
            texture.scale = asked.scale.unwrap_or(texture.scale);
            texture.rotation = asked.rotation.map_or(0.0, f32::to_radians);
            texture.filter = asked.filter.unwrap_or_default();
            texture.wrap_u = asked.wrap.unwrap_or_default();
            texture.wrap_v = texture.wrap_u;
            textures.push((*slot, Some(texture)));
        }
        let material = bench.material_mut(&reference)?;
        if let Some(name) = &self.name {
            material.name.clone_from(name);
        }
        match (self.style, &material.shading) {
            (Some(Style::Pbr), Shaded::Toon(_) | Shaded::Unlit(_)) => {
                material.shading = Material::new("").shading;
            }
            (Some(Style::Toon), Shaded::Pbr(_) | Shaded::Unlit(_)) => {
                material.shading = fresh("").shading;
            }
            _ => {}
        }
        if let Some(color) = self.color {
            material.base_color = color.light();
        }
        if let Some(emissive) = self.emissive {
            material.emissive = emissive.light().truncate();
        }
        material.alpha = self.alpha.unwrap_or(material.alpha);
        material.cutoff = match material.alpha {
            AlphaMode::Mask => Some(self.cutoff.or(material.cutoff).unwrap_or(0.5)),
            _ => None,
        };
        material.double_sided = self.double_sided.unwrap_or(material.double_sided);
        let is_toon_asked = self.shade.is_some()
            || self.toony.is_some()
            || self.shift.is_some()
            || self.outline.is_some()
            || self.outline_color.is_some()
            || self.rim.is_some()
            || self.rim_power.is_some()
            || self.matcap.is_some();
        match &mut material.shading {
            Shaded::Toon(toon) => {
                if self.metallic.is_some() || self.roughness.is_some() {
                    return Err("`metallic` and `roughness` need `style` pbr".to_owned());
                }
                self.toon(toon);
            }
            Shaded::Pbr(pbr) => {
                if is_toon_asked {
                    return Err(
                        "shade, toony, shift, outline, rim and matcap need `style` toon".to_owned(),
                    );
                }
                let PbrShading {
                    metallic,
                    roughness,
                    ..
                } = pbr;
                *metallic = self.metallic.unwrap_or(*metallic).clamp(0.0, 1.0);
                *roughness = self.roughness.unwrap_or(*roughness).clamp(0.0, 1.0);
            }
            Shaded::Unlit(_) => {
                if is_toon_asked || self.metallic.is_some() || self.roughness.is_some() {
                    return Err(
                        "the material is unlit; give `style` toon or pbr to shade it".to_owned(),
                    );
                }
            }
        }
        for (slot, texture) in textures {
            match texture {
                Some(texture) => {
                    material.textures.insert(slot, texture);
                }
                None => {
                    material.textures.remove(&slot);
                }
            }
            if let Some(paint) = &mut material.paint {
                paint.outputs.remove(&slot);
            }
        }
        Ok(())
    }
}

fn element(owner: Option<&Key>, name: &str) -> Told<ElementRef> {
    let owner = owner.cloned().map_or(Owner::Body, Owner::from);
    ElementRef::named(name, &owner).map_err(words)
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RemoveMaterial {
    material: String,
    owner: Option<Key>,
}

impl Act for RemoveMaterial {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let reference = element(self.owner.as_ref(), &self.material)?;
        let shown: Vec<String> = bench
            .document
            .parts_showing(&reference)
            .map(|(place, _)| place.to_string())
            .collect();
        if !shown.is_empty() {
            return Err(format!("{reference} is still shown by {}", listed(shown)));
        }
        bench.material_mut(&reference)?;
        if let Scope::Owner(owner) = &reference.scope {
            bench.materials(owner)?.materials.remove(&reference.key);
        }
        bench.document.drop_broken_references();
        Ok(())
    }
}

/// An image that holds a model's texture, turned into PNG when a model cannot hold its format.
pub(crate) fn stored(name: &str, bytes: Arc<[u8]>) -> Told<Image> {
    let kept = [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Webp];
    if let Some(format) = ImageFormat::detect(&bytes).filter(|format| kept.contains(format)) {
        return Ok(Image {
            name: name.to_owned(),
            format,
            bytes,
        });
    }
    let decoded = rikka_image::read(&bytes[..]).decode().map_err(words)?;
    let png = decoded.encode(rikka_image::Png).map_err(words)?;
    Ok(Image {
        name: name.to_owned(),
        format: ImageFormat::Png,
        bytes: png.into(),
    })
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct AddImage {
    image: Key,
    owner: Option<Key>,
    path: Option<PathBuf>,
    reference: Option<Key>,
}

impl Act for AddImage {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let bytes: Arc<[u8]> = match (&self.path, &self.reference) {
            (Some(path), None) => std::fs::read(path)
                .map_err(|error| format!("failed to read {}: {error}", path.display()))?
                .into(),
            (None, Some(reference)) => reference_bytes(bench, reference)?,
            _ => return Err("give either `path` or `reference`".to_owned()),
        };
        let image = stored(self.image.as_str(), bytes)?;
        let owner = self.owner.clone().map_or(Owner::Body, Owner::from);
        bench
            .materials(&owner)?
            .images
            .insert(self.image.clone(), image);
        Ok(())
    }
}

pub(crate) fn reference_bytes(bench: &Bench, reference: &Key) -> Told<Arc<[u8]>> {
    let references = &bench.supplies.references;
    references
        .get(reference)
        .map(|sight| Arc::clone(&sight.bytes))
        .ok_or_else(|| {
            format!(
                "there is no reference \"{reference}\"; there are {}",
                listed(references.keys())
            )
        })
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RemoveImage {
    image: String,
    owner: Option<Key>,
}

impl Act for RemoveImage {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let reference = element(self.owner.as_ref(), &self.image)?;
        let Scope::Owner(owner) = &reference.scope else {
            return Err(format!("{reference} is no image"));
        };
        bench
            .materials(owner)?
            .images
            .remove(&reference.key)
            .ok_or_else(|| format!("there is no image {reference}"))?;
        for note in bench.document.drop_broken_references() {
            bench.note(format!("dropped {note}"));
        }
        Ok(())
    }
}
