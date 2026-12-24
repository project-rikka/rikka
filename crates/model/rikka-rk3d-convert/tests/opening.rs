use rikka_model_core::{Error, Import, ModelFile};
use rikka_rk3d::{OutfitDefinition, Overwrite};
use rikka_rk3d_convert::BODY;
use rikka_types::CancelToken;

use crate::support::{MIKU, document, key, registry};

#[test]
fn every_outfit_opens_as_a_member() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("miku.rk3d");
    let mut document = document(MIKU);
    let mut summer = OutfitDefinition::new("夏服");
    summer.extends = Some(key("default"));
    let worn = document.resolve(Some(&key("default"))).unwrap();
    let garment = worn
        .parts
        .keys()
        .find(|place| place.owner.outfit().is_some())
        .unwrap()
        .clone();
    summer.remove.insert(garment);
    document.outfits.insert(
        key("summer"),
        rikka_rk3d::Outfit {
            definition: summer,
            ..rikka_rk3d::Outfit::default()
        },
    );
    document.save(&path, Overwrite::Never).unwrap();

    let registry = registry();
    let members = registry
        .container_for(&path)
        .unwrap()
        .members(&path, &CancelToken::new())
        .unwrap();
    let names: Vec<(&str, &str)> = members
        .entries()
        .iter()
        .map(|member| (member.name.as_str(), member.label.as_str()))
        .collect();
    assert_eq!(names[..2], [("default", "Default"), ("summer", "夏服")]);
    assert_eq!(names[2].0, BODY);
    assert_eq!(members.preferred(), Some(0));

    let triangles = |member: Option<&str>| {
        let file = match member {
            Some(member) => ModelFile::new(&path).with_member(member),
            None => ModelFile::new(&path),
        };
        Import::file(&file, registry.clone())
            .run()
            .unwrap()
            .triangle_count()
    };
    assert_eq!(triangles(None), triangles(Some("default")));
    assert!(triangles(Some("summer")) < triangles(Some("default")));
    assert!(triangles(Some(BODY)) < triangles(Some("summer")));

    let renamed = folder.path().join("miku");
    std::fs::copy(&path, &renamed).unwrap();
    assert!(Import::open(&renamed, registry.clone()).run().is_ok());
    std::fs::write(&path, b"PK\x03\x04 not a model").unwrap();
    let refused = Import::open(&path, registry).run();
    assert!(matches!(refused, Err(Error::Damaged(_))));
}
