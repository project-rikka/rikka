use crate::document::{
    AlphaMode, CLAMP_TO_EDGE, Document, Image as DescribedImage, Index, LINEAR,
    LINEAR_MIPMAP_LINEAR, MIRRORED_REPEAT, Material as DescribedMaterial, NEAREST,
    NormalTextureInfo, OcclusionTextureInfo, PbrMetallicRoughness, REPEAT,
    Sampler as DescribedSampler, Texture as DescribedTexture, TextureInfo, TextureInfoExtensions,
    TextureTransform,
};
use crate::uri;
use crate::write::buffer::Buffered;
use crate::write::image::{Portable, portable};
use rikka_model_core::ExportCtx;
use rikka_model_core::Model;
use rikka_model_core::Result;
use rikka_model_core::Warning;
use rikka_model_core::{Alpha, Material, Pbr, Shading, UvTransform};
use rikka_model_core::{Filter, Sampler, TextureId, Wrap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Images {
    Buffer,
    Data,
    Beside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toon {
    Flattened,
    Kept,
}
pub(crate) fn write(
    model: &Model,
    document: &mut Document,
    buffered: &mut Buffered,
    ctx: &mut ExportCtx<'_>,
    images: Images,
    toon: Toon,
) -> Result<()> {
    document.images = write_images(model, buffered, ctx, images)?;
    write_textures(model, document);
    document.materials = model
        .materials
        .iter()
        .map(|material| described(model, material, ctx, toon))
        .collect();
    if model
        .materials
        .iter()
        .any(|material| moves(model, material))
    {
        document.extensions_used.push(TEXTURE_TRANSFORM.to_owned());
    }
    Ok(())
}

const TEXTURE_TRANSFORM: &str = "KHR_texture_transform";

fn moves(model: &Model, material: &Material) -> bool {
    !material.uv_transform.is_identity()
        || material
            .textures
            .each()
            .into_iter()
            .flatten()
            .any(|texture| {
                model
                    .textures
                    .get(texture.index())
                    .and_then(|texture| texture.uv_transform)
                    .is_some_and(|transform| !transform.is_identity())
            })
}

fn write_images(
    model: &Model,
    buffered: &mut Buffered,
    ctx: &mut ExportCtx<'_>,
    images: Images,
) -> Result<Vec<DescribedImage>> {
    let mut written = Vec::with_capacity(model.images.len());
    for Portable { name, mime, bytes } in portable(&model.images, ctx)? {
        ctx.checkpoint()?;
        written.push(match images {
            Images::Buffer => DescribedImage {
                buffer_view: Some(buffered.raw(&bytes)),
                mime_type: Some(mime.to_owned()),
                name: Some(name),
                uri: None,
            },
            Images::Data => DescribedImage {
                uri: Some(uri::embed(mime, &bytes)),
                mime_type: Some(mime.to_owned()),
                name: Some(name),
                buffer_view: None,
            },
            Images::Beside => {
                ctx.write_resource(&name, &bytes)?;
                DescribedImage {
                    uri: Some(uri::relative(&name)),
                    mime_type: Some(mime.to_owned()),
                    name: Some(name),
                    buffer_view: None,
                }
            }
        });
    }
    Ok(written)
}

fn write_textures(model: &Model, document: &mut Document) {
    let mut samplers: Vec<Sampler> = Vec::new();
    document.textures = model
        .textures
        .iter()
        .map(|texture| {
            let sampler = samplers
                .iter()
                .position(|sampler| *sampler == texture.sampler)
                .unwrap_or_else(|| {
                    samplers.push(texture.sampler);
                    samplers.len() - 1
                });
            DescribedTexture {
                source: Some(texture.image.0),
                sampler: Some(sampler as Index),
                name: Some(texture.name.clone()).filter(|name| !name.is_empty()),
            }
        })
        .collect();

    document.samplers = samplers
        .into_iter()
        .map(|sampler| {
            let wrap = |wrap: Wrap| match wrap {
                Wrap::Repeat => REPEAT,
                Wrap::Mirror => MIRRORED_REPEAT,
                Wrap::Clamp => CLAMP_TO_EDGE,
            };
            let (mag, min) = match sampler.filter {
                Filter::Nearest => (NEAREST, NEAREST),
                Filter::Linear => (LINEAR, LINEAR_MIPMAP_LINEAR),
            };
            DescribedSampler {
                mag_filter: Some(mag),
                min_filter: Some(min),
                wrap_s: Some(wrap(sampler.wrap_u)),
                wrap_t: Some(wrap(sampler.wrap_v)),
                name: None,
            }
        })
        .collect();
}

fn described(
    model: &Model,
    material: &Material,
    ctx: &mut ExportCtx<'_>,
    toon: Toon,
) -> DescribedMaterial {
    let matte = Pbr {
        metallic: 0.0,
        ..Pbr::default()
    };
    let pbr = match (material.shading, toon) {
        (Shading::Pbr(pbr), _) => pbr,
        (Shading::Toon(toon), Toon::Kept) => Pbr {
            normal_scale: toon.normal_scale,
            ..matte
        },
        (Shading::Toon(_), Toon::Flattened) => {
            ctx.warn(Warning::Unsupported(format!(
                "material \"{}\": toon shading exported as metallic-roughness",
                material.name
            )));
            matte
        }
        (Shading::Unlit(unlit), _) => {
            if toon == Toon::Flattened && unlit.orders_transparency() {
                ctx.warn(Warning::Unsupported(format!(
                    "material \"{}\": depth writing and render order of unlit transparency are not exported",
                    material.name
                )));
            }
            matte
        }
    };
    if toon == Toon::Flattened && (!material.casts_shadow || !material.receives_shadow) {
        ctx.warn(Warning::Unsupported(format!(
            "material \"{}\": shadow casting and receiving flags are not exported",
            material.name
        )));
    }

    let info = |texture: Option<TextureId>| placed(model, material.uv_transform, texture?);
    let strength = material.emissive.max_element().max(1.0);
    let textures = &material.textures;
    DescribedMaterial {
        pbr_metallic_roughness: Some(PbrMetallicRoughness {
            base_color_factor: Some(material.base_color.to_array()),
            base_color_texture: info(textures.base_color),
            metallic_factor: Some(pbr.metallic),
            roughness_factor: Some(pbr.roughness),
            metallic_roughness_texture: info(textures.metallic_roughness),
        }),
        normal_texture: info(textures.normal).map(|texture_info| NormalTextureInfo {
            index: texture_info.index,
            tex_coord: texture_info.tex_coord,
            scale: Some(pbr.normal_scale),
            extensions: texture_info.extensions,
        }),
        occlusion_texture: info(textures.occlusion).map(|texture_info| OcclusionTextureInfo {
            index: texture_info.index,
            tex_coord: texture_info.tex_coord,
            strength: Some(pbr.occlusion_strength),
            extensions: texture_info.extensions,
        }),
        emissive_texture: info(textures.emissive),
        emissive_factor: Some((material.emissive / strength).to_array()),
        alpha_mode: match material.alpha {
            Alpha::Opaque => AlphaMode::Opaque,
            Alpha::Mask { .. } => AlphaMode::Mask,
            Alpha::Blend => AlphaMode::Blend,
        },
        alpha_cutoff: match material.alpha {
            Alpha::Mask { cutoff } => Some(cutoff),
            _ => None,
        },
        double_sided: material.double_sided,
        name: Some(material.name.clone()).filter(|name| !name.is_empty()),
        extensions: {
            let mut extensions = emissive_strength(strength);
            crate::write::khr::write(&mut extensions, &pbr, textures, &info);
            if let Shading::Unlit(_) = material.shading {
                extensions.unlit = Some(serde_json::Map::new());
            }
            extensions
        },
    }
}

fn emissive_strength(strength: f32) -> crate::document::MaterialExtensions {
    let mut extensions = crate::document::MaterialExtensions::default();
    if strength > 1.0 {
        extensions.emissive_strength = Some(crate::document::EmissiveStrength {
            emissive_strength: strength,
        });
    }
    extensions
}

fn transform_extensions(transform: UvTransform) -> TextureInfoExtensions {
    let mut extensions = TextureInfoExtensions::default();
    if !transform.is_identity() {
        extensions.texture_transform = Some(TextureTransform {
            offset: Some(transform.offset.to_array()),
            rotation: Some(transform.rotation),
            scale: Some(transform.scale.to_array()),
            tex_coord: None,
        });
    }
    extensions
}

fn placed(model: &Model, placement: UvTransform, texture: TextureId) -> Option<TextureInfo> {
    let held = model.textures.get(texture.index())?;
    Some(TextureInfo {
        index: texture.0,
        tex_coord: held.uv_set,
        extensions: transform_extensions(held.uv_transform.unwrap_or(placement)),
    })
}
