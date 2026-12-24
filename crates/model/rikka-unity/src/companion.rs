use std::cmp::Reverse;
use std::path;
use std::sync::Arc;

use rikka_model_core::path::{file_name, has_extension, stem};
use rikka_model_core::{
    Alpha, Companion, Error, Image, ImageId, ImportCtx, Input, MaterialId, Model, Result, Texture,
    TextureId, Warning,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::asset::{Guid, UnityMaterial};
use crate::avatar::{MODEL_EXTENSIONS, equip};
use crate::component::{UnityMaterialValues, UnityTexture};
use crate::look::{self, Look, RenderOrders};
use crate::source::{Place, Source};

const MATERIAL_EXTENSIONS: &[&str] = &["mat"];
const BLENDER_SUFFIX_DIGITS: usize = 3;

#[derive(Clone, Copy, Debug, Default)]
pub struct UnityCompanion;

impl Companion for UnityCompanion {
    fn complete(
        &self,
        model: &mut Model,
        input: &Input<'_>,
        ctx: &mut ImportCtx<'_>,
    ) -> Result<()> {
        let Some(path) = input.path().and_then(|path| path::absolute(path).ok()) else {
            return Ok(());
        };
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return Ok(());
        };
        if !has_extension(name, MODEL_EXTENSIONS) {
            return Ok(());
        }
        for place in Place::around(&path) {
            let fitted = place
                .open(&path, input.bytes(), ctx)
                .and_then(|source| fit(&source, model, name, None, ctx));
            match fitted {
                Ok(true) => return Ok(()),
                Ok(false) => {}
                Err(Error::Io(error)) => ctx.warn(Warning::MissingResource {
                    uri: place.path().display().to_string(),
                    reason: error.to_string(),
                }),
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

pub(crate) fn fit(
    source: &Source,
    model: &mut Model,
    file_name: &str,
    top: Option<Guid>,
    ctx: &mut ImportCtx<'_>,
) -> Result<bool> {
    let asset = identify(source, model, file_name);
    let dressed = dress_from(source, model, asset, ctx)?;
    match asset {
        Some(asset) => {
            equip(source, model, asset, top, dressed.unwrap_or_default());
            Ok(true)
        }
        None => Ok(dressed.is_some()),
    }
}

fn identify(source: &Source, model: &Model, file_name: &str) -> Option<Guid> {
    let paths = source.paths();
    let mut models = paths
        .iter()
        .filter(|(_, asset)| has_extension(asset, MODEL_EXTENSIONS));
    let rigged_alike = |guid: Guid| {
        source.meta(guid).is_some_and(|meta| {
            let bones = meta.human_bones();
            !bones.is_empty()
                && bones
                    .iter()
                    .all(|(_, name)| model.find_node(name).is_some())
        })
    };
    source
        .identical()
        .or_else(|| {
            models
                .clone()
                .find(|(_, asset)| self::file_name(asset).eq_ignore_ascii_case(file_name))
                .map(|(guid, _)| *guid)
        })
        .or_else(|| {
            models
                .find(|(guid, _)| rigged_alike(*guid))
                .map(|(guid, _)| *guid)
        })
}

type DressedMaterials = Vec<(MaterialId, UnityMaterialValues)>;

fn dress_from(
    source: &Source,
    model: &mut Model,
    asset: Option<Guid>,
    ctx: &mut ImportCtx<'_>,
) -> Result<Option<DressedMaterials>> {
    let bare = bare_materials(model);
    if bare.is_empty() {
        return Ok(None);
    }
    let paths = source.paths();
    match assign(source, &paths, model, &bare, asset) {
        Some(assignments) => dress(model, source, &paths, &assignments, ctx).map(Some),
        None => Ok(None),
    }
}

fn bare_materials(model: &Model) -> Vec<MaterialId> {
    model
        .materials
        .iter()
        .enumerate()
        .filter(|(_, material)| material.textures.base_color.is_none())
        .map(|(index, _)| MaterialId(index as u32))
        .collect()
}

fn assign(
    source: &Source,
    paths: &[(Guid, &str)],
    model: &Model,
    bare: &[MaterialId],
    asset: Option<Guid>,
) -> Option<Vec<(MaterialId, Guid)>> {
    let names: Vec<&str> = bare
        .iter()
        .map(|id| model.material(*id).name.as_str())
        .collect();
    let models: Vec<(Guid, &str)> = paths
        .iter()
        .filter(|(_, asset)| has_extension(asset, MODEL_EXTENSIONS))
        .copied()
        .collect();
    let remaps = |guid: Guid| {
        source
            .meta(guid)
            .map(|meta| meta.material_remaps())
            .unwrap_or_default()
    };

    let identified = asset.map(|guid| (guid, remaps(guid))).or_else(|| {
        models
            .iter()
            .map(|(guid, _)| (*guid, remaps(*guid)))
            .find(|(_, remapped)| {
                names
                    .iter()
                    .all(|name| resolve(name, |name| remapped_to(remapped, name)).is_some())
            })
    });
    let anchor = identified.as_ref().and_then(|(guid, _)| {
        paths
            .iter()
            .find(|(known, _)| known == guid)
            .map(|(_, asset)| *asset)
    });
    let remapped = identified
        .as_ref()
        .map(|(_, remapped)| remapped.as_slice())
        .unwrap_or_default();

    let materials: Vec<(Guid, &str)> = paths
        .iter()
        .filter(|(_, asset)| has_extension(asset, MATERIAL_EXTENSIONS))
        .copied()
        .collect();
    let named = |name: &str| {
        materials
            .iter()
            .filter(|(_, asset)| stem(asset) == name)
            .max_by_key(|(_, asset)| (shared_folders(asset, anchor), Reverse(*asset)))
            .map(|(guid, _)| *guid)
    };
    let assignments: Vec<(MaterialId, Guid)> = bare
        .iter()
        .zip(&names)
        .filter_map(|(id, name)| {
            let guid = resolve(name, |name| {
                remapped_to(remapped, name).or_else(|| named(name))
            })?;
            Some((*id, guid))
        })
        .collect();
    let accepted = match identified {
        Some(_) => !assignments.is_empty(),
        None => assignments.len() == bare.len(),
    };
    accepted.then_some(assignments)
}

fn dress(
    model: &mut Model,
    source: &Source,
    paths: &[(Guid, &str)],
    assignments: &[(MaterialId, Guid)],
    ctx: &mut ImportCtx<'_>,
) -> Result<DressedMaterials> {
    let paths: FxHashMap<Guid, &str> = paths.iter().copied().collect();
    let mut unity: Vec<(MaterialId, UnityMaterial)> = Vec::new();
    let mut used: Vec<Guid> = Vec::new();
    for &(id, guid) in assignments {
        match source.material(guid) {
            Some(material) => {
                unity.push((id, material));
                used.push(guid);
            }
            None => ctx.warn(Warning::MissingResource {
                uri: paths
                    .get(&guid)
                    .map_or_else(|| guid.to_string(), |path| (*path).to_owned()),
                reason: "not a readable unity material".to_owned(),
            }),
        }
    }
    let orders = RenderOrders::new(
        unity
            .iter()
            .filter(|(_, material)| look::alpha(material) == Alpha::Blend)
            .filter_map(|(_, material)| material.queue),
    );
    let looks: Vec<(MaterialId, Look)> = unity
        .iter()
        .map(|(id, material)| {
            let named = |guid: Guid| paths.get(&guid).map(|path| file_name(path).to_owned());
            (
                *id,
                look::look(model.material(*id), material, &orders, named),
            )
        })
        .collect();
    let is_detailed = ctx.options().detailed;
    let further = unity
        .iter()
        .filter(|(_, material)| is_detailed && look::is_liltoon(material))
        .flat_map(|(_, material)| material.textures().map(|(_, held)| held.texture));
    let wanted: FxHashSet<Guid> = looks
        .iter()
        .flat_map(|(_, look)| look.textures.iter().map(|(_, guid)| *guid))
        .chain(further)
        .collect();
    let contents = source.contents(&wanted, ctx)?;

    let mut textures: FxHashMap<Guid, TextureId> = FxHashMap::default();
    for (id, look) in looks {
        let mut material = look.material;
        for (slot, guid) in look.textures {
            let texture = add_texture(model, source, &paths, &contents, &mut textures, guid);
            *slot.of(&mut material.textures) = texture;
        }
        model.materials[id.index()] = material;
    }
    let mut values = Vec::new();
    if is_detailed {
        for (id, material) in &unity {
            if !look::is_liltoon(material) {
                continue;
            }
            let held = material
                .textures()
                .filter_map(|(name, held)| {
                    let texture = add_texture(
                        model,
                        source,
                        &paths,
                        &contents,
                        &mut textures,
                        held.texture,
                    )?;
                    let texture = model.texture(texture);
                    Some(UnityTexture {
                        name: name.to_owned(),
                        image: texture.image,
                        sampler: texture.sampler,
                        offset: held.offset,
                        scale: held.scale,
                    })
                })
                .collect();
            values.push((*id, material.values(held)));
        }
    }
    used.extend(textures.into_keys());
    model.metadata.companions.extend(source.companions(&used));
    Ok(values)
}

fn add_texture(
    model: &mut Model,
    source: &Source,
    paths: &FxHashMap<Guid, &str>,
    contents: &FxHashMap<Guid, Arc<[u8]>>,
    textures: &mut FxHashMap<Guid, TextureId>,
    guid: Guid,
) -> Option<TextureId> {
    if let Some(texture) = textures.get(&guid) {
        return Some(*texture);
    }
    let bytes = contents.get(&guid)?;
    let name = paths.get(&guid).map_or("", |path| file_name(path));
    let image = ImageId(model.images.len() as u32);
    model.images.push(Image::new(name, bytes.clone()));
    let texture = TextureId(model.textures.len() as u32);
    let sampler = source
        .meta(guid)
        .map(|meta| meta.sampler())
        .unwrap_or_default();
    model
        .textures
        .push(Texture::new(image).named(stem(name)).sampler(sampler));
    textures.insert(guid, texture);
    Some(texture)
}

fn resolve(name: &str, find: impl Fn(&str) -> Option<Guid>) -> Option<Guid> {
    find(name).or_else(|| blender_base(name).and_then(&find))
}

fn remapped_to(remapped: &[(String, Guid)], name: &str) -> Option<Guid> {
    remapped
        .iter()
        .find(|(known, _)| known == name)
        .map(|(_, guid)| *guid)
}

fn blender_base(name: &str) -> Option<&str> {
    let (base, suffix) = name.rsplit_once('.')?;
    (suffix.len() == BLENDER_SUFFIX_DIGITS && suffix.bytes().all(|byte| byte.is_ascii_digit()))
        .then_some(base)
}

fn shared_folders(path: &str, anchor: Option<&str>) -> usize {
    let Some(anchor) = anchor else {
        return 0;
    };
    folder(path)
        .split('/')
        .zip(folder(anchor).split('/'))
        .take_while(|(left, right)| left == right)
        .count()
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/')
        .map_or_else(Default::default, |(folder, _)| folder)
}
