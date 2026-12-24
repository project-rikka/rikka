use rikka_rk3d::{EditError, ElementNames, Owner, PartRef};

use crate::support::{element, key, part, sample};

#[test]
fn renames_reach_every_reference_and_lead_back() {
    let original = sample();
    let mut document = original.clone();
    let mut history = Vec::new();
    history.push(
        document
            .rename_outfit(&key("uniform"), key("winter"))
            .unwrap(),
    );
    history.push(
        document
            .rename_part(&part("body/torso"), key("trunk"))
            .unwrap(),
    );
    let elements = [
        (ElementNames::Bone, "body#hips", "pelvis"),
        (ElementNames::Morph, "body/trunk#smile", "grin"),
        (ElementNames::Region, "body/trunk#chest", "breast"),
        (ElementNames::Material, "winter#cotton", "linen"),
        (ElementNames::Image, "winter#cloth", "weave"),
        (ElementNames::Collider, "body#leg", "thigh"),
        (ElementNames::Shape, "body#bust", "volume"),
        (ElementNames::Expression, "body#happy", "joy"),
        (ElementNames::MmdBody, "winter/skirt#front", "panel"),
    ];
    for (names, from, to) in elements {
        history.push(
            document
                .rename_element(names, &element(from), key(to))
                .unwrap(),
        );
        let report = document.validate();
        assert!(report.is_empty(), "{from}: {report}");
    }
    let text = format!("{document:?}");
    for old in [
        "uniform/",
        "uniform#",
        "body/torso",
        "body#hips",
        "body#bust",
    ] {
        assert!(!text.contains(old), "{old} is left");
    }
    let mut forward = original.clone();
    for changes in &history {
        forward = forward.apply(changes).unwrap();
    }
    assert_eq!(forward, document);
    for changes in history.iter().rev() {
        document = document.apply(&changes.inverted()).unwrap();
    }
    assert_eq!(document, original);
}

#[test]
fn renames_refuse_taken_and_missing_keys() {
    let mut document = sample();
    let taken = document.rename_outfit(&key("uniform"), key("summer"));
    assert!(matches!(taken, Err(EditError::Taken(_))));
    let reserved = document.rename_outfit(&key("uniform"), key("body"));
    assert!(matches!(reserved, Err(EditError::Taken(_))));
    let missing = document.rename_element(ElementNames::Bone, &element("body#tail"), key("x"));
    assert!(matches!(missing, Err(EditError::Missing(_))));
    assert_eq!(document, sample());
}

#[test]
fn used_parts_and_outfits_stay() {
    let mut document = sample();
    let Err(EditError::InUse { users, .. }) = document.remove_part(&part("uniform/shirt")) else {
        panic!("the shirt is worn");
    };
    assert_eq!(
        users,
        [
            "outfits/summer/outfit.json",
            "outfits/uniform/outfit.json",
            "outfits/uniform/parts/tie/part.json",
        ]
    );
    assert!(document.remove_outfit(&key("uniform")).is_err());
    document.outfits.remove(&key("summer"));
    document.targets.vrchat = None;
    document.info.default_outfit = None;
    document.remove_outfit(&key("uniform")).unwrap();
    assert!(document.validate().is_empty(), "{}", document.validate());
}

#[test]
fn detached_outfit_looks_the_same_on_its_own() {
    let mut document = sample();
    let before = document.resolve(Some(&key("summer"))).unwrap();
    document.detach_outfit(&key("summer")).unwrap();
    let report = document.validate();
    assert!(report.is_empty(), "{report}");
    let after = document.resolve(Some(&key("summer"))).unwrap();
    assert!(after.notices.is_empty(), "{:?}", after.notices);
    assert_eq!(after.shapes, before.shapes);
    assert_eq!(after.parts.len(), before.parts.len());
    let skirt = PartRef::new(Owner::Outfit(key("summer")), key("skirt"));
    assert_eq!(after.morphs[&skirt.element(key("short"))], 1.0);
    let materials = &after.parts[&skirt].materials;
    assert_eq!(materials[&key("fabric")], element("summer#navy"));

    let copy = document.part(&skirt).unwrap();
    let source = document.part(&part("uniform/skirt")).unwrap();
    assert!(copy.mesh.is_related(&source.mesh));
    assert_ne!(copy.mesh.lineage, source.mesh.lineage);

    document.targets.vrchat = None;
    document.info.default_outfit = None;
    document.remove_outfit(&key("uniform")).unwrap();
    let alone = document.resolve(Some(&key("summer"))).unwrap();
    assert_eq!(alone, after);
}
