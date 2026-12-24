use std::collections::{BTreeMap, BTreeSet};

use rikka_rk3d::{Hidden, Notice};

use crate::support::{element, key, part, sample, selection};

#[test]
fn outfits_inherit_replace_and_remove() {
    let document = sample();
    let uniform = document.resolve(Some(&key("uniform"))).unwrap();
    let worn: Vec<String> = uniform.parts.keys().map(ToString::to_string).collect();
    assert_eq!(
        worn,
        [
            "body/torso",
            "uniform/shirt",
            "uniform/skirt",
            "uniform/tie"
        ]
    );
    assert!(uniform.parts[&part("uniform/tie")].optional);

    let summer = document.resolve(Some(&key("summer"))).unwrap();
    let worn: Vec<String> = summer.parts.keys().map(ToString::to_string).collect();
    assert_eq!(worn, ["body/torso", "summer/short-sleeve", "uniform/skirt"]);
    assert!(summer.notices.is_empty(), "{:?}", summer.notices);
    let skirt = &summer.parts[&part("uniform/skirt")];
    assert_eq!(skirt.materials[&key("fabric")], element("uniform#navy"));

    let bare = document.resolve(None).unwrap();
    assert_eq!(bare.parts.len(), 1);
}

#[test]
fn covering_ends_when_a_part_comes_off() {
    let mut document = sample();
    let uniform = document.outfits.get_mut(&key("uniform")).unwrap();
    uniform.definition.optional = BTreeSet::from([part("uniform/shirt"), part("uniform/tie")]);
    let torso = part("body/torso");
    let shrink = element("body/torso#shrink");

    let worn = document.resolve(Some(&key("uniform"))).unwrap();
    assert_eq!(
        worn.parts[&torso].hidden,
        Hidden::Regions(BTreeSet::from([key("chest")]))
    );
    assert_eq!(worn.morphs[&shrink], 1.0);
    let hidden = worn.parts[&torso]
        .hidden
        .faces(&document.part(&torso).unwrap().mesh);
    assert_eq!(hidden, [1, 2]);

    let taken = BTreeSet::from([part("uniform/shirt")]);
    let open = document
        .resolve_without(Some(&key("uniform")), &taken)
        .unwrap();
    assert_eq!(open.parts[&torso].hidden, Hidden::Nothing);
    assert_eq!(open.morphs[&shrink], 0.0);
    assert!(!open.is_complete());
    assert!(open.notices.contains(&Notice::MissingRequirement {
        part: part("uniform/tie"),
        required: part("uniform/shirt"),
    }));
}

#[test]
fn morphs_take_the_value_with_most_say() {
    let document = sample();
    let uniform = document.resolve(Some(&key("uniform"))).unwrap();
    assert_eq!(uniform.shapes[&key("bust")], 0.25);
    assert_eq!(uniform.morphs[&element("body/torso#smile")], 0.125);
    assert_eq!(uniform.morphs[&element("uniform/skirt#bust-large")], 0.25);
    assert_eq!(uniform.morphs[&element("uniform/skirt#short")], 0.0);

    let summer = document.resolve(Some(&key("summer"))).unwrap();
    assert_eq!(summer.morphs[&element("uniform/skirt#short")], 1.0);
    assert_eq!(summer.morphs[&element("uniform/skirt#bust-large")], 0.6);

    let grinning = document.expressed(&uniform, &BTreeMap::from([(key("grin"), 1.0)]));
    assert_eq!(grinning.morphs[&element("body/torso#smile")], 0.625);
    let beaming = document.expressed(&uniform, &BTreeMap::from([(key("happy"), 1.0)]));
    assert_eq!(beaming.morphs[&element("body/torso#smile")], 1.0);
}

#[test]
fn parent_edits_leave_the_child_savable() {
    let mut document = sample();
    let uniform = document.outfits.get_mut(&key("uniform")).unwrap();
    for gone in ["uniform/shirt", "uniform/skirt", "uniform/tie"] {
        uniform.definition.wear.remove(&part(gone));
    }
    uniform.definition.optional.clear();
    assert!(document.to_bytes().is_ok());
    let summer = document.resolve(Some(&key("summer"))).unwrap();
    assert!(summer.notices.contains(&Notice::NotWorn {
        outfit: key("summer"),
        part: part("uniform/shirt"),
    }));
    assert!(summer.notices.contains(&Notice::WithoutEffect {
        outfit: key("summer"),
        element: "uniform/skirt#short".to_owned(),
    }));
    assert!(!summer.parts.contains_key(&part("summer/short-sleeve")));
}

#[test]
fn covering_by_kind_finds_whatever_is_worn() {
    let mut document = sample();
    let shirt = document.part_mut(&part("uniform/shirt")).unwrap();
    shirt.definition.covers.hide = BTreeSet::from([selection("@bottom"), selection("@hair")]);
    let uniform = document.resolve(Some(&key("uniform"))).unwrap();
    assert_eq!(
        uniform.parts[&part("uniform/skirt")].hidden,
        Hidden::Everything
    );
    assert!(uniform.notices.contains(&Notice::CoversNothing {
        part: part("uniform/shirt"),
        covered: selection("@hair"),
    }));
}

#[test]
fn heels_lift_the_figure() {
    let mut document = sample();
    for (name, height) in [("uniform/shirt", 0.02), ("uniform/skirt", 0.06)] {
        let held = document.part_mut(&part(name)).unwrap();
        held.definition.covers.floor_offset = Some(height);
    }
    let uniform = document.resolve(Some(&key("uniform"))).unwrap();
    assert_eq!(uniform.floor_offset, 0.06);
    assert!(
        uniform
            .notices
            .iter()
            .any(|notice| matches!(notice, Notice::FloorOffsets { .. }))
    );
}
