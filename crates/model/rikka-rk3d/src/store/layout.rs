use crate::document::{ImageFormat, MeshPlace};
use crate::key::Key;
use crate::reference::{Owner, PartRef};

pub(crate) const MODEL: &str = "model.json";
pub(crate) const POSES: &str = "poses.json";
pub(crate) const APPROVALS: &str = "approvals.json";
pub(crate) const BODY: &str = "body/body.json";
pub(crate) const SKELETON: &str = "body/skeleton.json";
pub(crate) const EXPRESSIONS: &str = "body/expressions.json";
pub(crate) const VRCHAT: &str = "targets/vrchat.json";
pub(crate) const VRM: &str = "targets/vrm.json";
pub(crate) const MMD: &str = "targets/mmd.json";
pub(crate) const ENGINE: &str = "targets/engine.json";

pub(crate) const JSON: &str = ".json";
const ARRAY: &str = ".bin";

/// Images are packed as they are; everything else is deflated.
pub(crate) fn is_deflated(path: &str) -> bool {
    path.ends_with(JSON) || path.ends_with(ARRAY)
}

pub(crate) fn animation(key: &Key) -> String {
    format!("animations/{key}{JSON}")
}

pub(crate) fn owner_folder(owner: &Owner) -> String {
    match owner {
        Owner::Body => "body".to_owned(),
        Owner::Outfit(key) => format!("outfits/{key}"),
    }
}

pub(crate) fn outfit(key: &Key) -> String {
    format!("outfits/{key}/outfit.json")
}

pub(crate) fn materials(owner: &Owner) -> String {
    format!("{}/materials.json", owner_folder(owner))
}

pub(crate) fn image(owner: &Owner, key: &Key, format: ImageFormat) -> String {
    format!(
        "{}/images/{key}.{}",
        owner_folder(owner),
        format.extension()
    )
}

pub(crate) fn part(part: &PartRef) -> String {
    format!("{}/part.json", part_folder(part))
}

fn part_folder(part: &PartRef) -> String {
    format!("{}/parts/{}", owner_folder(&part.owner), part.part)
}

pub(crate) fn array(part: &PartRef, mesh: &MeshPlace, name: &str) -> String {
    let folder = part_folder(part);
    match mesh {
        MeshPlace::Shown => format!("{folder}/mesh/{name}{ARRAY}"),
        MeshPlace::Cage => format!("{folder}/cage/{name}{ARRAY}"),
        MeshPlace::Level(level) => format!("{folder}/levels/{level}/{name}{ARRAY}"),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Animation(Key),
    Outfit(Key),
    Part(PartRef),
}

pub(crate) fn place(path: &str) -> Option<Place> {
    let steps: Vec<&str> = path.split('/').collect();
    let key = |text: &str| Key::new(text).ok();
    match steps[..] {
        ["animations", file] => key(file.strip_suffix(JSON)?).map(Place::Animation),
        ["outfits", outfit, "outfit.json"] => key(outfit)
            .filter(|key| !Owner::is_reserved(key))
            .map(Place::Outfit),
        ["body", "parts", part, "part.json"] => {
            Some(Place::Part(PartRef::new(Owner::Body, key(part)?)))
        }
        ["outfits", outfit, "parts", part, "part.json"] => {
            let owner = Owner::from(key(outfit)?);
            Some(Place::Part(PartRef::new(owner, key(part)?)))
        }
        _ => None,
    }
}
