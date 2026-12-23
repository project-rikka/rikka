use std::collections::BTreeSet;

use super::Scene;
use crate::slots::{channel_slot, texture_slot};
use crate::uv::from_lower_left;
use rikka_model_core::{
    Alpha, Filter, ImageId, Material as ModelMaterial, MaterialTextures, Sampler, Shading, Texture,
    TextureChannel, TextureId, UvTransform, Wrap,
};
use rikka_rk3d::{
    AlphaMode, ElementRef, Filtering, Key, Material, Owner, Scope, TextureChannelUse, TextureSlot,
    TextureUse, Wrapping,
};

impl Scene<'_> {
    pub(super) fn add_materials(&mut self) {
        let mut wanted: BTreeSet<ElementRef> = self
            .resolved
            .parts
            .values()
            .flat_map(|worn| worn.materials.values().cloned())
            .collect();
        if let Some(thumbnail) = self
            .document
            .targets
            .vrm
            .as_ref()
            .and_then(|vrm| vrm.meta.thumbnail.as_ref())
        {
            let thumbnail = thumbnail.resolved(&Scope::Owner(Owner::Body));
            self.thumbnail = self.held_image(&thumbnail);
        }
        wanted.retain(|material| self.source_material(material).is_some());
        for place in wanted {
            let Some((owner, source)) = self
                .source_material(&place)
                .map(|(owner, source)| (owner, source.clone()))
            else {
                continue;
            };
            let material = self.material(&place, &owner, &source);
            let id = self.builder.add_material(material);
            self.materials.insert(place, id);
        }
    }

    pub(super) fn source_material(&self, place: &ElementRef) -> Option<(Owner, &Material)> {
        let Scope::Owner(owner) = &place.scope else {
            return None;
        };
        let materials = self.document.materials_of(owner)?;
        Some((owner.clone(), materials.materials.get(&place.key)?))
    }

    fn material(&mut self, place: &ElementRef, owner: &Owner, source: &Material) -> ModelMaterial {
        let mut textures = MaterialTextures::default();
        let mut placement = UvTransform::default();
        if let Some(base) = source.textures.get(&TextureSlot::BaseColor) {
            placement = transform_of(base);
        }
        for (&slot, texture) in &source.textures {
            let uv_set = match &texture.uv {
                Some(uv) => self.uv_set(place, &source.name, uv),
                None => 0,
            };
            let Some(id) = self.texture(owner, texture, uv_set, placement) else {
                continue;
            };
            *texture_slot(&mut textures, slot) = Some(id);
            if let Some(channel) = channel_slot(&mut textures.channels, slot) {
                *channel = channel_of(texture.channel);
            }
        }
        ModelMaterial {
            name: source.name.clone(),
            base_color: source.base_color,
            emissive: source.emissive,
            alpha: match source.alpha {
                AlphaMode::Opaque => Alpha::Opaque,
                AlphaMode::Mask => Alpha::Mask {
                    cutoff: source.cutoff.unwrap_or(0.5),
                },
                AlphaMode::Blend => Alpha::Blend,
            },
            double_sided: source.double_sided,
            casts_shadow: source.casts_shadow,
            receives_shadow: source.receives_shadow,
            shading: Shading::from(&source.shading),
            textures,
            uv_transform: placement,
        }
    }

    fn texture(
        &mut self,
        owner: &Owner,
        texture: &TextureUse,
        uv_set: u32,
        placement: UvTransform,
    ) -> Option<TextureId> {
        let image = texture.image.resolved(&Scope::Owner(owner.clone()));
        let image = self.held_image(&image)?;
        let own = transform_of(texture);
        let described = Texture {
            uv_set,
            uv_transform: (own != placement).then_some(own),
            ..Texture::new(image).sampler(Sampler {
                filter: match texture.filter {
                    Filtering::Linear => Filter::Linear,
                    Filtering::Nearest => Filter::Nearest,
                },
                wrap_u: wrap_of(texture.wrap_u),
                wrap_v: wrap_of(texture.wrap_v),
            })
        };
        let known = self
            .builder
            .model()
            .textures
            .iter()
            .position(|known| *known == described);
        Some(match known {
            Some(index) => TextureId(index as u32),
            None => self.builder.add_texture(described),
        })
    }

    pub(super) fn held_image(&mut self, image: &ElementRef) -> Option<ImageId> {
        let mut images = std::mem::take(&mut self.images);
        let id = self.add_image(&mut images, image);
        self.images = images;
        id
    }

    fn uv_set(&mut self, material: &ElementRef, name: &str, uv: &Key) -> u32 {
        let found = self
            .resolved
            .parts
            .iter()
            .filter(|(_, worn)| worn.materials.values().any(|shown| shown == material))
            .filter_map(|(place, _)| self.document.part(place))
            .find_map(|part| part.mesh.uv_maps.iter().position(|map| map.key == *uv));
        let index = found.unwrap_or(0) as u32;
        if index > 0 && !self.purpose.is_detailed() {
            self.lose(format!(
                "\"{name}\" reads a picture through a further UV map, and only the first is kept"
            ));
            return 0;
        }
        index
    }
}

fn transform_of(texture: &TextureUse) -> UvTransform {
    from_lower_left(UvTransform {
        offset: texture.offset,
        scale: texture.scale,
        rotation: texture.rotation,
    })
}

fn wrap_of(wrapping: Wrapping) -> Wrap {
    match wrapping {
        Wrapping::Repeat => Wrap::Repeat,
        Wrapping::Mirror => Wrap::Mirror,
        Wrapping::Clamp => Wrap::Clamp,
    }
}

fn channel_of(channel: TextureChannelUse) -> TextureChannel {
    match channel {
        TextureChannelUse::Convention => TextureChannel::Convention,
        TextureChannelUse::Red => TextureChannel::Red,
        TextureChannelUse::Green => TextureChannel::Green,
        TextureChannelUse::Blue => TextureChannel::Blue,
        TextureChannelUse::Alpha => TextureChannel::Alpha,
    }
}
