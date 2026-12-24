use std::path::Path;

use rikka_model_core::path::{file_name, has_extension};
use rikka_model_core::{
    Container, ContainerInfo, Error, ImportCtx, Input, Member, Members, Model, Registry, Result,
};
use rikka_types::CancelToken;
use rustc_hash::FxHashSet;

use crate::asset::Guid;
use crate::avatar::{Family, MODEL_EXTENSIONS, main_model};
use crate::companion::fit;
use crate::package::Package;
use crate::source::Source;

const INFO: ContainerInfo = ContainerInfo {
    name: "Unity package",
    extensions: &["unitypackage"],
};

#[derive(Clone, Copy, Debug, Default)]
pub struct UnityPackages;

struct Avatar {
    name: String,
    prefab: Guid,
    model: Guid,
}

fn avatars(source: &Source, family: &Family) -> Vec<Avatar> {
    let paths = source.paths();
    family
        .tops()
        .into_iter()
        .filter_map(|top| {
            let model = main_model(source, family, top)?;
            let (_, model_path) = paths.iter().find(|(guid, _)| *guid == model)?;
            let (_, extension) = model_path.rsplit_once('.')?;
            let (prefab_path, _) = family.path(top).rsplit_once('.')?;
            Some(Avatar {
                name: format!("{prefab_path}.{extension}"),
                prefab: family.guid(top),
                model,
            })
        })
        .collect()
}

impl Container for UnityPackages {
    fn info(&self) -> ContainerInfo {
        INFO
    }

    fn members(&self, path: &Path, cancel: &CancelToken) -> Result<Members> {
        let package = Package::open(path, &|| match cancel.is_cancelled() {
            true => Err(Error::Cancelled),
            false => Ok(()),
        })?;
        let source = Source::Package(package);
        let family = Family::new(source.prefabs(None));
        let avatars = avatars(&source, &family);
        let worn: FxHashSet<Guid> = family
            .tops()
            .into_iter()
            .flat_map(|top| family.sources(top))
            .collect();
        let mut members: Vec<String> = source
            .paths()
            .into_iter()
            .filter(|(guid, asset)| has_extension(asset, MODEL_EXTENSIONS) && !worn.contains(guid))
            .map(|(_, asset)| asset.to_owned())
            .chain(avatars.into_iter().map(|avatar| avatar.name))
            .collect();
        members.sort_unstable();
        members.dedup();
        Ok(Members::new(members.into_iter().map(Member::new)))
    }

    fn read(
        &self,
        path: &Path,
        member: &str,
        registry: &Registry,
        ctx: &mut ImportCtx<'_>,
    ) -> Result<Model> {
        let mut source = Source::Package(Package::open(path, &|| ctx.checkpoint())?);
        let family = Family::new(source.prefabs(None));
        let avatar = avatars(&source, &family)
            .into_iter()
            .find(|avatar| avatar.name == member);
        let (guid, top) = match avatar {
            Some(avatar) => (avatar.model, Some(avatar.prefab)),
            None => {
                let guid = source
                    .paths()
                    .into_iter()
                    .find(|(_, asset)| *asset == member)
                    .map(|(guid, _)| guid)
                    .ok_or_else(|| Error::Read {
                        uri: member.to_owned(),
                        reason: format!("not in {}", path.display()),
                    })?;
                (guid, None)
            }
        };
        let Source::Package(package) = &mut source else {
            unreachable!("the source was opened as a package");
        };
        package.identify(guid);
        let bytes = package.model(guid, ctx)?;
        let input = Input::new(&bytes, Some(Path::new(member)));
        let importer = registry
            .importer_for(&input)
            .ok_or_else(|| Error::UnknownFormat(member.to_owned()))?;
        let mut model = importer.read(&input, ctx)?;
        if model.metadata.importer.is_empty() {
            model.metadata.importer = importer.info().name;
        }
        fit(&source, &mut model, file_name(member), top, ctx)?;
        Ok(model)
    }
}
