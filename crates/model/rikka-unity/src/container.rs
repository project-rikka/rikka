use std::path::Path;

use rikka_model_core::path::{file_name, has_extension};
use rikka_model_core::{
    Container, ContainerInfo, Error, ImportCtx, Input, Model, Registry, Result,
};
use rikka_types::CancelToken;

use crate::companion::{MODEL_EXTENSIONS, dress_from};
use crate::package::Package;
use crate::source::Source;

const INFO: ContainerInfo = ContainerInfo {
    name: "Unity package",
    extensions: &["unitypackage"],
};

#[derive(Clone, Copy, Debug, Default)]
pub struct UnityPackages;

impl Container for UnityPackages {
    fn info(&self) -> ContainerInfo {
        INFO
    }

    fn members(&self, path: &Path, cancel: &CancelToken) -> Result<Vec<String>> {
        let package = Package::open(path, &|| match cancel.is_cancelled() {
            true => Err(Error::Cancelled),
            false => Ok(()),
        })?;
        let mut members: Vec<String> = package
            .paths()
            .filter(|(_, asset)| has_extension(asset, MODEL_EXTENSIONS))
            .map(|(_, asset)| asset.to_owned())
            .collect();
        members.sort_unstable();
        Ok(members)
    }

    fn read(
        &self,
        path: &Path,
        member: &str,
        registry: &Registry,
        ctx: &mut ImportCtx<'_>,
    ) -> Result<Model> {
        let mut package = Package::open(path, &|| ctx.checkpoint())?;
        let guid = package
            .paths()
            .find(|(_, asset)| *asset == member)
            .map(|(guid, _)| guid)
            .ok_or_else(|| Error::Read {
                uri: member.to_owned(),
                reason: format!("not in {}", path.display()),
            })?;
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
        dress_from(
            &Source::Package(package),
            &mut model,
            file_name(member),
            ctx,
        )?;
        Ok(model)
    }
}
