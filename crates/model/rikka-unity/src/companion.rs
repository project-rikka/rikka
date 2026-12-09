use std::cmp::Reverse;
use std::path;

use rikka_model_core::path::{file_name, has_extension, stem};
use rikka_model_core::{
    Alpha, Companion, Error, Image, ImageId, ImportCtx, Input, MaterialId, Model, Result, Texture,
    TextureId, Warning,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::asset::{Guid, UnityMaterial};
use crate::look::{self, Look, RenderOrders};
use crate::source::{Place, Source};

pub(crate) const MODEL_EXTENSIONS: &[&str] = &["fbx", "obj", "dae", "blend"];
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
        if !has_extension(name, MODEL_EXTENSIONS) || bare_materials(model).is_empty() {
            return Ok(());
        }
        for place in Place::around(&path) {
            let dressed = place
                .open(&path, input.bytes(), ctx)
                .and_then(|source| dress_from(&source, model, name, ctx));
            match dressed {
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

pub(crate) fn dress_from(
    source: &Source,
    model: &mut Model,
    file_name: &str,
    ctx: &mut ImportCtx<'_>,
) -> Result<bool> {
    let bare = bare_materials(model);
    if bare.is_empty() {
        return Ok(false);
    }
    let paths = source.paths();
    match assign(source, &paths, model, &bare, file_name) {
        Some(assignments) => dress(model, source, &paths, &assignments, ctx).map(|()| true),
        None => Ok(false),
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
    model_name: &str,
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

    let identified = source
        .identical()
        .or_else(|| {
            models
                .iter()
                .find(|(_, asset)| file_name(asset).eq_ignore_ascii_case(model_name))
                .map(|(guid, _)| *guid)
        })
        .map(|guid| (guid, remaps(guid)))
        .or_else(|| {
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
) -> Result<()> {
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
    let wanted: FxHashSet<Guid> = looks
        .iter()
        .flat_map(|(_, look)| look.textures.iter().map(|(_, guid)| *guid))
        .collect();
    let contents = source.contents(&wanted, ctx)?;

    let mut textures: FxHashMap<Guid, TextureId> = FxHashMap::default();
    for (id, look) in looks {
        let mut material = look.material;
        for (slot, guid) in look.textures {
            let texture = match textures.get(&guid) {
                Some(texture) => Some(*texture),
                None => contents.get(&guid).map(|bytes| {
                    let name = paths.get(&guid).map_or("", |path| file_name(path));
                    let image = ImageId(model.images.len() as u32);
                    model.images.push(Image::new(name, bytes.clone()));
                    let texture = TextureId(model.textures.len() as u32);
                    model.textures.push(
                        Texture::new(image).named(stem(name)).sampler(
                            source
                                .meta(guid)
                                .map(|meta| meta.sampler())
                                .unwrap_or_default(),
                        ),
                    );
                    textures.insert(guid, texture);
                    texture
                }),
            };
            *slot.of(&mut material.textures) = texture;
        }
        model.materials[id.index()] = material;
    }
    used.extend(textures.into_keys());
    model.metadata.companions.extend(source.companions(&used));
    Ok(())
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
