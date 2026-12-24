use std::path::Path;

use files_convert::{ModelFormat, Target, offers};
use rikka_mime::Database;
use rikka_model::rk3d::FromFile;
use rikka_model::{ModelFile, registry};
use rikka_rk3d::{Document, Key, Outfit, OutfitDefinition, Overwrite};

use crate::support::{names, succeeded};

const AVATAR: &str = "../../../../../crates/model/rikka-vrm/assets/avatar.vrm";

#[test]
fn avatars_become_documents_and_packages() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let source = folder.path().join("avatar.vrm");
    std::fs::copy(AVATAR, &source).expect("copy avatar");

    succeeded(&[&source], Target::Model(ModelFormat::Rk3d), "");
    succeeded(&[&source], Target::Model(ModelFormat::Unity), "");
    assert_eq!(
        names(folder.path()),
        ["avatar.rk3d", "avatar.unitypackage", "avatar.vrm"]
    );
    let document = Document::load(folder.path().join("avatar.rk3d")).expect("read document");
    assert!(document.document.targets.vrm.is_some());
}

#[test]
fn every_outfit_is_written_side_by_side() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let source = folder.path().join("girl.rk3d");
    let mut document = FromFile::new(&ModelFile::new(AVATAR), registry())
        .convert()
        .expect("convert avatar")
        .document;
    document.outfits.insert(
        Key::new("summer").expect("a key"),
        Outfit {
            definition: OutfitDefinition::new("夏服"),
            ..Outfit::default()
        },
    );
    let outfits = document.outfits.len();
    document
        .save(&source, Overwrite::Never)
        .expect("write document");

    succeeded(&[&source], Target::Model(ModelFormat::Vrm), "");

    let written = names(&folder.path().join("girl"));
    assert_eq!(written.len(), outfits, "{written:?}");
    assert!(written.contains(&"girl 夏服.vrm".to_owned()), "{written:?}");
}

#[test]
fn documents_offer_every_format_but_their_own() {
    let mime = Database::builtin();
    let offered = |name: &str| {
        let kind = mime.for_file(Path::new(name));
        offers([(name, &kind)])
    };
    let document = offered("girl.rk3d");
    assert!(document.contains(&Target::Model(ModelFormat::Vrm)));
    assert!(document.contains(&Target::Model(ModelFormat::Unity)));
    assert!(!document.contains(&Target::Model(ModelFormat::Rk3d)));
    let scenery = offered("chair.glb");
    assert!(scenery.contains(&Target::Model(ModelFormat::Rk3d)));
    assert!(!scenery.contains(&Target::Model(ModelFormat::Unity)));
}
