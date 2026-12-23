use serde::Serialize;
use serde::de::DeserializeOwned;

use super::files::{ApprovalsFile, ExpressionsFile, MaterialsFile, PosesFile};
use super::layout::{self, Place};
use crate::document::{Body, Document, ModelInfo, Outfit, Targets};

pub(crate) trait Shelf {
    type Error;

    fn put(&mut self, path: String, file: &impl Serialize) -> Result<(), Self::Error>;
}

pub(crate) trait Supply {
    type Error;

    fn paths(&self) -> Vec<String>;

    fn take<T: DeserializeOwned + Serialize>(
        &mut self,
        path: &str,
    ) -> Result<Option<T>, Self::Error>;

    fn needed<T: DeserializeOwned + Serialize + Default>(
        &mut self,
        path: &str,
    ) -> Result<T, Self::Error>;
}

pub(crate) fn put_all<S: Shelf>(document: &Document, shelf: &mut S) -> Result<(), S::Error> {
    if !document.poses.is_empty() {
        let poses = document.poses.clone();
        shelf.put(layout::POSES.to_owned(), &PosesFile { poses })?;
    }
    if !document.approvals.is_empty() {
        let approvals = document.approvals.clone();
        shelf.put(layout::APPROVALS.to_owned(), &ApprovalsFile { approvals })?;
    }
    for (key, animation) in &document.animations {
        shelf.put(layout::animation(key), animation)?;
    }
    let targets = &document.targets;
    if let Some(target) = &targets.vrchat {
        shelf.put(layout::VRCHAT.to_owned(), target)?;
    }
    if let Some(target) = &targets.vrm {
        shelf.put(layout::VRM.to_owned(), target)?;
    }
    if let Some(target) = &targets.mmd {
        shelf.put(layout::MMD.to_owned(), target)?;
    }
    if let Some(target) = &targets.engine {
        shelf.put(layout::ENGINE.to_owned(), target)?;
    }
    let body = &document.body;
    shelf.put(layout::BODY.to_owned(), &body.definition)?;
    shelf.put(layout::SKELETON.to_owned(), &body.skeleton)?;
    if !body.expressions.is_empty() {
        let expressions = body.expressions.clone();
        shelf.put(
            layout::EXPRESSIONS.to_owned(),
            &ExpressionsFile { expressions },
        )?;
    }
    for (key, outfit) in &document.outfits {
        shelf.put(layout::outfit(key), &outfit.definition)?;
    }
    for owner in document.owners() {
        if let Some(materials) = document.materials_of(&owner)
            && !(materials.images.is_empty() && materials.materials.is_empty())
        {
            let file = MaterialsFile::from_materials(materials);
            shelf.put(layout::materials(&owner), &file)?;
        }
    }
    Ok(())
}

pub(crate) fn take_all<S: Supply>(info: ModelInfo, supply: &mut S) -> Result<Document, S::Error> {
    let mut document = Document::new(info);
    document.poses = supply
        .take::<PosesFile>(layout::POSES)?
        .map(|file| file.poses)
        .unwrap_or_default();
    document.approvals = supply
        .take::<ApprovalsFile>(layout::APPROVALS)?
        .map(|file| file.approvals)
        .unwrap_or_default();
    document.targets = Targets {
        vrchat: supply.take(layout::VRCHAT)?,
        vrm: supply.take(layout::VRM)?,
        mmd: supply.take(layout::MMD)?,
        engine: supply.take(layout::ENGINE)?,
    };
    document.body = Body {
        definition: supply.needed(layout::BODY)?,
        skeleton: supply.needed(layout::SKELETON)?,
        expressions: supply
            .take::<ExpressionsFile>(layout::EXPRESSIONS)?
            .map(|file| file.expressions)
            .unwrap_or_default(),
        ..Body::default()
    };
    for path in supply.paths() {
        match layout::place(&path) {
            Some(Place::Animation(key)) => {
                if let Some(animation) = supply.take(&path)? {
                    document.animations.insert(key, animation);
                }
            }
            Some(Place::Outfit(key)) => {
                if let Some(definition) = supply.take(&path)? {
                    let outfit = Outfit {
                        definition,
                        ..Outfit::default()
                    };
                    document.outfits.insert(key, outfit);
                }
            }
            Some(Place::Part(_)) | None => {}
        }
    }
    Ok(document)
}
