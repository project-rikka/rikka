use std::collections::{BTreeMap, BTreeSet};

use rikka_mmd::{Pmx, PmxMaterialFlags, PmxSphereMode, PmxToon};
use rikka_model_core::{
    Alpha, Filter, ImageId, Material as ModelMaterial, MaterialId, TextureChannel, TextureId, Wrap,
};
use rikka_rk3d::{
    AlphaMode, ElementRef, Filtering, Image, ImageFormat, Key, KeyMaker, Material, MaterialTargets,
    Materials, MmdMaterial, MmdSphere, MmdToon, Names, Owner, Shaded, TextureChannelUse,
    TextureSlot, TextureUse, Wrapping,
};
use rustc_hash::FxHashMap;

use super::parts::pending_material;
use super::{Reading, first_outfit};
use crate::export::ENGLISH;
use crate::slots::{channel_slot, texture_slot};
use crate::uv::from_upper_left;

const PLAIN: &str = "plain";

impl Reading<'_> {
    pub(super) fn read_materials(&mut self) {
        let mut users: BTreeMap<Option<MaterialId>, BTreeSet<Owner>> = BTreeMap::new();
        for (place, part) in &self.parts {
            for slot in &part.definition.materials {
                users
                    .entry(pending_material(&slot.material))
                    .or_default()
                    .insert(place.owner.clone());
            }
        }
        let owner_of = |users: Option<&BTreeSet<Owner>>| match users {
            Some(users) if users.contains(&Owner::Body) => Owner::Body,
            Some(users) => users.first().cloned().unwrap_or_default(),
            None => Owner::Body,
        };
        let mut keys: BTreeMap<Owner, KeyMaker> = BTreeMap::new();
        let mut places: BTreeMap<Option<MaterialId>, ElementRef> = BTreeMap::new();
        for index in 0..self.model.materials.len() {
            let id = MaterialId(index as u32);
            let owner = owner_of(users.get(&Some(id)));
            let fallback = format!("material-{}", index + 1);
            let key = keys
                .entry(owner.clone())
                .or_default()
                .make(&self.model.material(id).name, &fallback);
            places.insert(Some(id), ElementRef::owned(owner, key));
        }
        if let Some(users) = users.get(&None) {
            let owner = owner_of(Some(users));
            let key = keys.entry(owner.clone()).or_default().make(PLAIN, PLAIN);
            places.insert(None, ElementRef::owned(owner, key));
        }
        let images = self.read_images(&places);
        for (material, place) in &places {
            let read = match material {
                Some(id) => self.material(*id, place, &images),
                None => Material::new("Plain"),
            };
            let rikka_rk3d::Scope::Owner(owner) = &place.scope else {
                continue;
            };
            self.held_materials(owner)
                .materials
                .insert(place.key.clone(), read);
        }
        for part in self.parts.values_mut() {
            for slot in &mut part.definition.materials {
                if let Some(place) = places.get(&pending_material(&slot.material)) {
                    slot.material = place.clone();
                }
            }
        }
        self.materials = places
            .into_iter()
            .filter_map(|(material, place)| Some((material?, place)))
            .collect();
    }

    fn held_materials(&mut self, owner: &Owner) -> &mut Materials {
        match owner {
            Owner::Body => &mut self.document.body.materials,
            Owner::Outfit(_) => {
                &mut self
                    .document
                    .outfits
                    .entry(first_outfit())
                    .or_default()
                    .materials
            }
        }
    }

    fn read_images(
        &mut self,
        places: &BTreeMap<Option<MaterialId>, ElementRef>,
    ) -> FxHashMap<ImageId, ElementRef> {
        let mut users: FxHashMap<ImageId, BTreeSet<Owner>> = FxHashMap::default();
        for (material, place) in places {
            let (Some(material), rikka_rk3d::Scope::Owner(owner)) = (material, &place.scope) else {
                continue;
            };
            for texture in self
                .model
                .material(*material)
                .textures
                .each()
                .into_iter()
                .flatten()
            {
                let image = self.model.texture(texture).image;
                users.entry(image).or_default().insert(owner.clone());
            }
            for image in self.pmx_images(*material) {
                users.entry(image).or_default().insert(owner.clone());
            }
        }
        let mut keys: BTreeMap<Owner, KeyMaker> = BTreeMap::new();
        let mut held = FxHashMap::default();
        for (index, image) in self.model.images.iter().enumerate() {
            let id = ImageId(index as u32);
            let name = rikka_model_core::path::file_name(&image.name);
            let Some(format) = ImageFormat::detect(&image.bytes) else {
                self.lose(format!(
                    "image \"{name}\" is of a kind the format does not keep"
                ));
                continue;
            };
            let owner = match users.get(&id) {
                Some(users) if !users.contains(&Owner::Body) => {
                    users.first().cloned().unwrap_or_default()
                }
                _ => Owner::Body,
            };
            let stem = rikka_model_core::path::stem(name).to_owned();
            let fallback = format!("image-{}", index + 1);
            let key = keys
                .entry(owner.clone())
                .or_default()
                .make(&stem, &fallback);
            held.insert(id, ElementRef::owned(owner.clone(), key.clone()));
            let image = Image {
                name: name.to_owned(),
                format,
                bytes: std::sync::Arc::clone(&image.bytes),
            };
            self.held_materials(&owner).images.insert(key, image);
        }
        self.images = held.clone();
        held
    }

    fn pmx_images(&self, material: MaterialId) -> Vec<ImageId> {
        let Some(pmx) = self.model.extensions.get::<Pmx>() else {
            return Vec::new();
        };
        let Some(held) = pmx.materials.get(material.index()) else {
            return Vec::new();
        };
        let toon = match held.toon {
            PmxToon::Texture(index) => index,
            PmxToon::Shared(_) => None,
        };
        [held.texture, held.sphere, toon]
            .into_iter()
            .flatten()
            .filter_map(|index| self.pmx_image(pmx, index))
            .collect()
    }

    fn pmx_image(&self, pmx: &Pmx, index: usize) -> Option<ImageId> {
        let path = pmx.textures.get(index)?;
        self.model
            .images
            .iter()
            .position(|image| image.name == *path)
            .map(|index| ImageId(index as u32))
    }

    fn material(
        &mut self,
        id: MaterialId,
        place: &ElementRef,
        images: &FxHashMap<ImageId, ElementRef>,
    ) -> Material {
        let source = self.model.material(id);
        let mut held = source.textures;
        let mut textures = BTreeMap::new();
        for &slot in TextureSlot::ALL {
            let Some(texture) = *texture_slot(&mut held, slot) else {
                continue;
            };
            let channel = channel_slot(&mut held.channels, slot).map(|channel| *channel);
            if let Some(texture) = self.texture_use(source, texture, channel, place, images) {
                textures.insert(slot, texture);
            }
        }
        let mut shading = Shaded::from(&source.shading);
        if let Shaded::Toon(toon) = &mut shading
            && !toon.outline.width.is_finite()
        {
            toon.outline.width = 0.0;
        }
        let pmx = self.model.extensions.get::<Pmx>();
        let mmd = pmx.and_then(|pmx| pmx.materials.get(id.index()));
        let mut names = Names::new();
        if let Some(english) = mmd
            .map(|mmd| mmd.english_name.clone())
            .filter(|name| !name.is_empty())
        {
            names.insert(Key::new(ENGLISH).expect("the name is a key"), english);
        }
        Material {
            names,
            base_color: source.base_color,
            emissive: source.emissive,
            alpha: match source.alpha {
                Alpha::Opaque => AlphaMode::Opaque,
                Alpha::Mask { .. } => AlphaMode::Mask,
                Alpha::Blend => AlphaMode::Blend,
            },
            cutoff: match source.alpha {
                Alpha::Mask { cutoff } => Some(cutoff),
                Alpha::Opaque | Alpha::Blend => None,
            },
            double_sided: source.double_sided,
            casts_shadow: source.casts_shadow,
            receives_shadow: source.receives_shadow,
            shading,
            textures,
            paint: None,
            targets: MaterialTargets {
                liltoon: self.liltoon(id, place, images),
                mmd: pmx
                    .zip(mmd)
                    .map(|(pmx, mmd)| self.mmd_material(pmx, mmd, place, images)),
            },
            ..Material::new(source.name.clone())
        }
    }

    fn texture_use(
        &self,
        material: &ModelMaterial,
        id: TextureId,
        channel: Option<TextureChannel>,
        place: &ElementRef,
        images: &FxHashMap<ImageId, ElementRef>,
    ) -> Option<TextureUse> {
        let texture = self.model.texture(id);
        let image = from_home(images.get(&texture.image)?, place);
        let transform = from_upper_left(texture.uv_transform.unwrap_or(material.uv_transform));
        Some(TextureUse {
            uv: self.uv_key(id, texture.uv_set),
            offset: transform.offset,
            scale: transform.scale,
            rotation: transform.rotation,
            wrap_u: wrapping(texture.sampler.wrap_u),
            wrap_v: wrapping(texture.sampler.wrap_v),
            filter: filtering(texture.sampler.filter),
            channel: match channel.unwrap_or_default() {
                TextureChannel::Convention => TextureChannelUse::Convention,
                TextureChannel::Red => TextureChannelUse::Red,
                TextureChannel::Green => TextureChannelUse::Green,
                TextureChannel::Blue => TextureChannelUse::Blue,
                TextureChannel::Alpha => TextureChannelUse::Alpha,
            },
            ..TextureUse::new(image)
        })
    }

    fn uv_key(&self, texture: TextureId, set: u32) -> Option<Key> {
        if set == 0 {
            return None;
        }
        self.parts
            .values()
            .filter(|part| {
                part.definition.materials.iter().any(|slot| {
                    pending_material(&slot.material).is_some_and(|material| {
                        self.model
                            .material(material)
                            .textures
                            .each()
                            .contains(&Some(texture))
                    })
                })
            })
            .find_map(|part| part.mesh.uv_maps.get(set as usize))
            .map(|map| map.key.clone())
    }

    fn mmd_material(
        &self,
        pmx: &Pmx,
        source: &rikka_mmd::PmxMaterial,
        place: &ElementRef,
        images: &FxHashMap<ImageId, ElementRef>,
    ) -> MmdMaterial {
        let has = |flag| source.flags.has(flag);
        let image = |index: Option<usize>| {
            let image = self.pmx_image(pmx, index?)?;
            Some(from_home(images.get(&image)?, place))
        };
        MmdMaterial {
            diffuse: source.diffuse,
            specular: source.specular,
            specular_power: source.specular_power,
            ambient: source.ambient,
            double_sided: has(PmxMaterialFlags::DOUBLE_SIDED),
            ground_shadow: has(PmxMaterialFlags::GROUND_SHADOW),
            casts_shadow: has(PmxMaterialFlags::CASTS_SHADOW),
            receives_shadow: has(PmxMaterialFlags::RECEIVES_SHADOW),
            outline: has(PmxMaterialFlags::OUTLINE),
            vertex_color: has(PmxMaterialFlags::VERTEX_COLOR),
            points: has(PmxMaterialFlags::POINTS),
            lines: has(PmxMaterialFlags::LINES),
            edge_color: source.edge_color,
            edge_size: source.edge_size,
            texture: image(source.texture),
            sphere: image(source.sphere),
            sphere_mode: match source.sphere_mode {
                PmxSphereMode::None => MmdSphere::None,
                PmxSphereMode::Multiply => MmdSphere::Multiply,
                PmxSphereMode::Add => MmdSphere::Add,
                PmxSphereMode::SubTexture => MmdSphere::SubTexture,
            },
            toon: match source.toon {
                PmxToon::Shared(index) => MmdToon::Shared { index },
                PmxToon::Texture(index) => match image(index) {
                    Some(image) => MmdToon::Texture { image },
                    None => MmdToon::None,
                },
            },
            memo: source.memo.clone(),
        }
    }
}

pub(super) fn wrapping(wrap: Wrap) -> Wrapping {
    match wrap {
        Wrap::Repeat => Wrapping::Repeat,
        Wrap::Mirror => Wrapping::Mirror,
        Wrap::Clamp => Wrapping::Clamp,
    }
}

pub(super) fn filtering(filter: Filter) -> Filtering {
    match filter {
        Filter::Linear => Filtering::Linear,
        Filter::Nearest => Filtering::Nearest,
    }
}

pub(super) fn from_home(image: &ElementRef, place: &ElementRef) -> ElementRef {
    match image.scope == place.scope {
        true => ElementRef::local(image.key.clone()),
        false => image.clone(),
    }
}
