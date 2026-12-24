mod assets;
mod avatar;
mod descriptor;
mod dynamics;
mod material;
mod meta;
mod prefab;
mod rank;
mod script;
mod wardrobe;

use std::collections::BTreeSet;

use rikka_model_core::Warning;
use rikka_rk3d::{Document, Key, OutfitMenu};
use rikka_unity::UnityPackageWriter;

use crate::error::{Error, Result};
use assets::Assets;

/// Which avatars go into a Unity package.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnityContents {
    /// One avatar for each of these outfits, or for the bare body.
    pub outfits: Vec<Option<Key>>,
    /// One more avatar that changes between these outfits while it is worn.
    pub menu: Option<OutfitMenu>,
}

impl UnityContents {
    /// Every outfit, or the body when there is none, and the menu the document asks for.
    #[must_use]
    pub fn whole(document: &Document) -> UnityContents {
        let outfits: Vec<Option<Key>> = document.outfits.keys().cloned().map(Some).collect();
        UnityContents {
            outfits: match outfits.is_empty() {
                true => vec![None],
                false => outfits,
            },
            menu: document
                .targets
                .vrchat
                .as_ref()
                .and_then(|vrchat| vrchat.menu.clone()),
        }
    }
}

/// A package a Unity project must have before the avatars work in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UnityNeed {
    VrchatSdk,
    ModularAvatar,
    LilToon,
}

impl UnityNeed {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::VrchatSdk => "VRChat SDK - Avatars",
            Self::ModularAvatar => "Modular Avatar",
            Self::LilToon => "lilToon",
        }
    }

    /// The oldest version that has everything the avatars use.
    #[must_use]
    pub fn version(self) -> &'static str {
        match self {
            Self::VrchatSdk => "3.7.0",
            Self::ModularAvatar => script::MODULAR_AVATAR_MINIMUM,
            Self::LilToon => "1.8.0",
        }
    }
}

/// A finished `.unitypackage` and what its user should know.
#[derive(Clone, Debug)]
pub struct UnityPackage {
    pub bytes: Vec<u8>,
    pub needs: BTreeSet<UnityNeed>,
    pub warnings: Vec<Warning>,
}

/// Writes avatars for VRChat with their models, materials and textures. The same document always
/// gives assets with the same ids, so a project keeps its references when it imports a newer
/// package.
pub fn to_unity_package(document: &Document, contents: &UnityContents) -> Result<UnityPackage> {
    let mut assets = Assets::new(document);
    for outfit in &contents.outfits {
        avatar::write_outfit(&mut assets, outfit.as_ref())?;
    }
    if let Some(menu) = &contents.menu {
        wardrobe::write(&mut assets, menu)?;
    }
    if assets.is_empty() {
        return Err(Error::NoMesh);
    }
    let Assets {
        made,
        needs,
        mut warnings,
        ..
    } = assets;
    let mut writer = UnityPackageWriter::new(Vec::new());
    for asset in &made {
        writer.add(asset)?;
    }
    let mut seen = Vec::new();
    warnings.retain(|warning| {
        let is_new = !seen.contains(warning);
        if is_new {
            seen.push(warning.clone());
        }
        is_new
    });
    Ok(UnityPackage {
        bytes: writer.finish()?,
        needs,
        warnings,
    })
}
