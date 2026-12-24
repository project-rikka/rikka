use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Read;

use rikka_model_core::glam::{Quat, Vec3};
use rikka_model_core::{HumanBone, Import, ModelFile, PartSlot, Pbr, Shading};
use rikka_rk3d::{
    Axes, Collider, ColliderShape, Constraint, ConstraintSource, ConstraintStage, Contact,
    ContactContent, ContactShape, Covers, Curve, CurveKey, Document, ElementRef, EyeLook, LipSync,
    LookRotations, OutfitDefinition, OutfitMenu, Owner, PartRef, Permission, PhysBone, Receiver,
    ReceiverKind, Region, Rule, Scope, Selected, Selection, Shaded, Swing, SwingJoint, TextureSlot,
    TextureUse, VrchatTarget,
};
use rikka_rk3d_convert::{
    Error, FromFile, Purpose, UnityContents, UnityNeed, to_model, to_unity_package,
};
use rikka_types::CancelToken;
use rikka_unity::UnityAvatar;

use crate::support::{AVATAR, MIKU, assert_same_cloud, document, key, registry, vertices};

fn bone(document: &Document, human: HumanBone) -> ElementRef {
    let bones = &document.body.skeleton.bones;
    let found = bones.iter().find(|bone| bone.human == Some(human)).unwrap();
    ElementRef::body(found.key.clone())
}

fn files(package: &[u8]) -> Vec<(String, String)> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(package));
    let mut parts: std::collections::BTreeMap<String, (String, String)> = Default::default();
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        let path = entry.path().unwrap().to_string_lossy().into_owned();
        let (guid, part) = path.split_once('/').unwrap();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let held = parts.entry(guid.to_owned()).or_default();
        match part {
            "pathname" => held.0 = text,
            "asset" => held.1 = text,
            _ => {}
        }
    }
    parts.into_values().collect()
}

fn text(files: &[(String, String)], ending: &str) -> String {
    let found = files.iter().find(|(path, _)| path.ends_with(ending));
    found
        .unwrap_or_else(|| panic!("{ending} is packed"))
        .1
        .clone()
}

fn part_of(document: &Document, slot: PartSlot) -> PartRef {
    let mut found = document
        .parts()
        .filter(|(_, part)| part.definition.slot == slot)
        .map(|(place, _)| place);
    found.next().unwrap()
}

#[test]
fn avatar_reads_back_as_it_was() {
    let document = document(AVATAR);
    let package = to_unity_package(&document, &UnityContents::whole(&document)).unwrap();
    assert!(package.needs.contains(&UnityNeed::VrchatSdk));
    assert!(package.needs.contains(&UnityNeed::LilToon));
    let again = to_unity_package(&document, &UnityContents::whole(&document)).unwrap();
    assert!(
        package.bytes == again.bytes,
        "the same document gives the same package"
    );

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("avatar.unitypackage");
    std::fs::write(&path, &package.bytes).unwrap();
    let registry = registry();
    let members = registry
        .container_for(&path)
        .unwrap()
        .members(&path, &CancelToken::new())
        .unwrap();
    assert_eq!(members.entries().len(), document.outfits.len().max(1));

    let outfit = document.info.default_outfit.clone();
    let shown = to_model(&document, outfit.as_ref(), Purpose::Unity).unwrap();
    let read = Import::open(&path, registry.clone()).run().unwrap();
    assert_same_cloud(&vertices(&shown), &vertices(&read), 2e-3, "avatar");
    let avatar = read.extensions.get::<UnityAvatar>().unwrap();
    assert!(avatar.humanoid.missing().next().is_none());
    let textured = read
        .materials
        .iter()
        .filter(|material| material.textures.base_color.is_some())
        .count();
    let expected = shown
        .materials
        .iter()
        .filter(|material| material.textures.base_color.is_some())
        .count();
    assert_eq!(textured, expected);

    let converted = FromFile::new(&ModelFile::new(&path), registry)
        .convert()
        .unwrap()
        .document;
    let swings = |document: &Document| -> usize {
        document
            .parts()
            .map(|(_, part)| part.definition.swings.len())
            .sum()
    };
    assert_eq!(swings(&document), swings(&converted));
    let expressions = &converted.body.expressions;
    assert!(
        expressions
            .iter()
            .any(|held| held.name.ends_with("Fcl_EYE_Close"))
    );
    let morphs = || expressions.iter().flat_map(|held| &held.morphs);
    let distinct: HashSet<&ElementRef> = morphs().map(|bind| &bind.morph).collect();
    assert_eq!(distinct.len(), morphs().count());
    let vrchat = converted.targets.vrchat.as_ref().unwrap();
    assert_eq!(vrchat.lip_sync, LipSync::Visemes);
    assert!(
        (1.0..2.0).contains(&vrchat.viewpoint.y),
        "{}",
        vrchat.viewpoint
    );
}

#[test]
fn everything_vrchat_knows_survives() {
    let mut document = document(AVATAR);
    document.outfits.clear();
    document.info.default_outfit = None;
    let head = bone(&document, HumanBone::Head);
    let hand = bone(&document, HumanBone::LeftHand);
    let arm = bone(&document, HumanBone::LeftLowerArm);
    let turn = Quat::from_euler(rikka_model_core::glam::EulerRot::XYZ, 0.3, -0.5, 0.2);
    let place = part_of(&document, PartSlot::Body);
    let swinging = document
        .body
        .skeleton
        .bones
        .iter()
        .find(|bone| bone.human.is_none())
        .map(|bone| ElementRef::body(bone.key.clone()))
        .unwrap();
    for part in document.body.parts.values_mut() {
        let definition = &mut std::sync::Arc::make_mut(part).definition;
        definition.swings.clear();
        definition.colliders.clear();
    }
    document.body.skeleton.constraints.clear();
    document.body.skeleton.colliders = vec![Collider {
        key: key("head-ball"),
        name: "HeadBall".to_owned(),
        bone: head.clone(),
        shape: ColliderShape::Capsule {
            start: Vec3::new(0.0, 0.01, 0.02),
            end: Vec3::new(0.05, 0.1, 0.02),
            radius: 0.08,
        },
        inside: true,
        global: true,
        bones_as_spheres: false,
        groups: Vec::new(),
    }];
    let physbone = PhysBone {
        pull: Curve {
            value: 0.4,
            keys: vec![
                CurveKey {
                    time: 0.0,
                    value: 1.0,
                    in_slope: 0.0,
                    out_slope: -0.5,
                },
                CurveKey {
                    time: 1.0,
                    value: 0.5,
                    in_slope: -0.5,
                    out_slope: 0.0,
                },
            ],
        },
        gravity: 0.3.into(),
        endpoint: Vec3::new(0.1, 0.2, 0.3),
        grabbing: Permission {
            myself: true,
            others: false,
        },
        posing: Permission::NOBODY,
        parameter: Some("Hair".to_owned()),
        ..PhysBone::default()
    };
    let contact = Contact {
        key: key("poke"),
        name: "Poke".to_owned(),
        bone: head.clone(),
        shape: ContactShape::Capsule {
            radius: 0.1,
            height: 0.4,
        },
        position: Vec3::new(0.02, 0.05, 0.1),
        rotation: turn,
        tags: BTreeSet::from(["Hand".to_owned(), "Finger".to_owned()]),
        content: BTreeSet::from([ContactContent::Avatar]),
        local_only: true,
        receiver: Some(Receiver {
            kind: ReceiverKind::Proximity,
            allow_self: false,
            allow_others: true,
            parameter: "Poked".to_owned(),
            value: 1.0,
            min_velocity: 0.25,
        }),
    };
    let rule = Rule::Rotation {
        sources: vec![ConstraintSource {
            bone: hand,
            weight: 0.75,
        }],
        axes: Axes {
            x: true,
            y: false,
            z: true,
        },
        at_rest: turn,
        offset: turn.inverse(),
        local: true,
        freeze_to_world: false,
    };
    document.body.skeleton.constraints.push(Constraint {
        key: key("twist"),
        bone: arm,
        stage: ConstraintStage::BeforePhysics,
        order: 0,
        enabled: true,
        weight: 0.5,
        rule: rule.clone(),
    });
    let part = std::sync::Arc::make_mut(document.body.parts.get_mut(&place.part).unwrap());
    part.definition.contacts = vec![contact.clone()];
    part.definition.swings = vec![Swing {
        key: key("lock"),
        name: "Lock".to_owned(),
        joints: vec![SwingJoint::new(swinging)],
        radius: 0.03,
        colliders: vec![ElementRef::body(key("head-ball"))],
        vrm: None,
        physbone: Some(physbone.clone()),
    }];
    let eyes = LookRotations {
        up: turn,
        ..LookRotations::default()
    };
    let blink = {
        let morph = &part.mesh.morphs;
        morph.first().map(|morph| place.element(morph.key.clone()))
    };
    let vrchat = VrchatTarget {
        viewpoint: Vec3::new(0.01, 1.4, 0.1),
        lip_sync: LipSync::None,
        eyes: Some(EyeLook {
            left_eye: eyes,
            right_eye: eyes,
            excitement: 0.25,
            confidence: 0.75,
            eyelids: blink.map(|blink| rikka_rk3d::Eyelids {
                blink: Some(blink),
                ..Default::default()
            }),
        }),
        colliders: Default::default(),
        face_tracking: false,
        rank: None,
        mobile_rank: None,
        menu: None,
    };
    document.targets.vrchat = Some(vrchat.clone());
    document.drop_broken_references();
    let package = to_unity_package(&document, &UnityContents::whole(&document)).unwrap();

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("avatar.unitypackage");
    std::fs::write(&path, package.bytes).unwrap();
    let read = FromFile::new(&ModelFile::new(&path), registry())
        .convert()
        .unwrap()
        .document;

    let near = |one: Vec3, other: Vec3| one.distance(other) < 1e-3;
    let same_turn = |one: Quat, other: Quat| one.dot(other).abs() > 1.0 - 1e-5;
    let target = read.targets.vrchat.as_ref().unwrap();
    assert!(
        near(target.viewpoint, vrchat.viewpoint),
        "{}",
        target.viewpoint
    );
    let looked = target.eyes.as_ref().unwrap();
    assert_eq!((looked.excitement, looked.confidence), (0.25, 0.75));
    assert!(same_turn(looked.left_eye.up, turn));
    let eyelids = vrchat.eyes.unwrap().eyelids;
    assert_eq!(looked.eyelids.is_some(), eyelids.is_some());

    let (_, holder) = read
        .parts()
        .find(|(_, part)| !part.definition.swings.is_empty())
        .unwrap();
    let swing = &holder.definition.swings[0];
    assert!((swing.radius - 0.03).abs() < 1e-5);
    assert_eq!(swing.colliders.len(), 1);
    let kept = swing.physbone.as_ref().unwrap();
    assert!(near(kept.endpoint, physbone.endpoint));
    assert_eq!(
        PhysBone {
            endpoint: physbone.endpoint,
            ignored: BTreeSet::new(),
            ..kept.clone()
        },
        physbone
    );
    let held = read
        .parts()
        .flat_map(|(_, part)| part.definition.contacts.clone())
        .next()
        .unwrap();
    assert_eq!(held.shape, contact.shape);
    assert_eq!(held.tags, contact.tags);
    assert_eq!(held.receiver, contact.receiver);
    assert!(held.local_only && near(held.position, contact.position));
    assert!(same_turn(held.rotation, turn));

    let constraint = &read.body.skeleton.constraints[0];
    assert_eq!(constraint.weight, 0.5);
    let Rule::Rotation {
        sources,
        axes,
        at_rest,
        offset,
        local,
        ..
    } = &constraint.rule
    else {
        panic!("{:?}", constraint.rule);
    };
    assert_eq!(sources[0].weight, 0.75);
    assert_eq!((axes.x, axes.y, axes.z, *local), (true, false, true, true));
    assert!(same_turn(*at_rest, turn) && same_turn(*offset, turn.inverse()));

    let colliders: Vec<&Collider> = read
        .body
        .skeleton
        .colliders
        .iter()
        .chain(
            read.parts()
                .flat_map(|(_, part)| &part.definition.colliders),
        )
        .collect();
    let [collider] = colliders[..] else {
        panic!("{colliders:?}");
    };
    assert!(collider.inside && collider.global);
    let ColliderShape::Capsule { start, end, radius } = collider.shape else {
        panic!("{collider:?}");
    };
    assert!(near(start, Vec3::new(0.0, 0.01, 0.02)) && near(end, Vec3::new(0.05, 0.1, 0.02)));
    assert!((radius - 0.08).abs() < 1e-5);
}

#[test]
fn materials_share_a_picture_only_when_it_comes_out_the_same() {
    let mut document = document(AVATAR);
    let shown: BTreeSet<ElementRef> = document
        .body
        .parts
        .values()
        .flat_map(|part| &part.definition.materials)
        .map(|slot| slot.material.clone())
        .filter(|material| material.scope == Scope::Owner(Owner::Body))
        .collect();
    assert!(shown.len() >= 3);
    let picture = document
        .body
        .materials
        .images
        .keys()
        .next()
        .unwrap()
        .clone();
    for (place, metallic) in shown.iter().zip([0.2, 0.2, 0.8]) {
        let materials = &mut document.body.materials.materials;
        let material = materials.get_mut(&place.key).unwrap();
        let shading = Shading::Pbr(Pbr {
            metallic,
            ..Pbr::default()
        });
        material.shading = Shaded::from(&shading);
        material.textures = BTreeMap::from([(
            TextureSlot::MetallicRoughness,
            TextureUse::new(ElementRef::local(picture.clone())),
        )]);
    }
    let package = to_unity_package(&document, &UnityContents::whole(&document)).unwrap();
    let files = files(&package.bytes);
    let made = files.iter().filter(|(path, _)| path.contains("_gloss"));
    assert_eq!(made.count(), 2);
}

fn changing() -> (Document, UnityContents) {
    let mut document = document(MIKU);
    let first = key("default");
    let worn = document.resolve(Some(&first)).unwrap();
    let garments: Vec<PartRef> = worn
        .parts
        .keys()
        .filter(|place| place.owner != Owner::Body)
        .cloned()
        .collect();
    let (body, _) = document
        .body
        .parts
        .iter()
        .max_by_key(|(_, part)| part.mesh.face_count())
        .unwrap();
    let body = PartRef::new(Owner::Body, body.clone());
    let region = key("belly");
    let skin = std::sync::Arc::make_mut(document.body.parts.get_mut(&body.part).unwrap());
    let faces: Vec<u32> = skin.mesh.faces.iter().copied().take(20).collect();
    skin.mesh.regions.insert(
        region.clone(),
        Region {
            name: "Belly".to_owned(),
            faces: faces.into(),
        },
    );
    let cover = &garments[0];
    let outfit = document.outfits.get_mut(&first).unwrap();
    let part = std::sync::Arc::make_mut(outfit.parts.get_mut(&cover.part).unwrap());
    part.definition.covers = Covers {
        hide: BTreeSet::from([Selection {
            selected: Selected::Part(body),
            region: Some(region),
        }]),
        ..Covers::default()
    };
    let mut second = OutfitDefinition::new("夏服");
    second.extends = Some(first.clone());
    second.remove.insert(cover.clone());
    second.optional.insert(garments[1].clone());
    let second = rikka_rk3d::Outfit {
        definition: second,
        ..rikka_rk3d::Outfit::default()
    };
    document.outfits.insert(key("summer"), second);
    let menu = OutfitMenu {
        outfits: vec![first.clone(), key("summer")],
        first,
    };
    let contents = UnityContents {
        outfits: Vec::new(),
        menu: Some(menu),
    };
    (document, contents)
}

#[test]
fn wardrobe_changes_clothes_by_menu() {
    let (document, contents) = changing();
    let package = to_unity_package(&document, &contents).unwrap();
    assert!(package.needs.contains(&UnityNeed::ModularAvatar));
    let files = files(&package.bytes);
    let prefab = text(&files, "_Wardrobe.prefab");
    let count = |what: &str| prefab.matches(what).count();
    assert_eq!(count("name: Wardrobe/Outfit"), 2);
    assert_eq!(
        count("name: Wardrobe/Part/"),
        2,
        "a switch and what it does"
    );
    assert_eq!(count("isDefault: 1\n  automaticValue"), 3);
    assert_eq!(
        count("guid: 762726b8618cac7419e39bdc2b572b3d"),
        1,
        "one mesh is cut"
    );
    assert_eq!(
        count("guid: 8c38d6a064dbe9b91f24ee30e85c3c4f"),
        1,
        "by one tile"
    );
    assert!(prefab.contains("m_Name: \"\\u590F\\u670D\""));

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("wardrobe.unitypackage");
    std::fs::write(&path, &package.bytes).unwrap();
    let read = Import::open(&path, registry()).run().unwrap();
    let whole = to_model(&document, Some(&key("default")), Purpose::Unity).unwrap();
    let hidden = 20;
    assert_eq!(read.triangle_count(), whole.triangle_count() + hidden);
}

#[test]
fn loose_parts_cover_each_other_only_while_both_are_worn() {
    let (mut document, _) = changing();
    let first = key("default");
    let outfit = document.outfits.get_mut(&first).unwrap();
    let places: Vec<PartRef> = outfit
        .parts
        .keys()
        .map(|part| PartRef::new(Owner::Outfit(first.clone()), part.clone()))
        .collect();
    let [over, under] = &places[..] else {
        panic!("{places:?}");
    };
    outfit.definition.optional.extend(places.iter().cloned());
    let hem = key("hem");
    let part = std::sync::Arc::make_mut(outfit.parts.get_mut(&under.part).unwrap());
    let faces: Vec<u32> = part.mesh.faces.iter().copied().take(8).collect();
    part.mesh.regions.insert(
        hem.clone(),
        Region {
            name: "Hem".to_owned(),
            faces: faces.into(),
        },
    );
    let part = std::sync::Arc::make_mut(outfit.parts.get_mut(&over.part).unwrap());
    part.definition.covers.hide = BTreeSet::from([Selection {
        selected: Selected::Part(under.clone()),
        region: Some(hem),
    }]);
    let contents = UnityContents {
        outfits: Vec::new(),
        menu: Some(OutfitMenu {
            outfits: vec![first.clone()],
            first,
        }),
    };
    let package = to_unity_package(&document, &contents).unwrap();
    let prefab = text(&files(&package.bytes), "_Wardrobe.prefab");
    let count = |what: &str| prefab.matches(what).count();
    assert_eq!(count("guid: 762726b8618cac7419e39bdc2b572b3d"), 1);
    assert_eq!(
        count(&format!("name: Wardrobe/Part/{over}")),
        3,
        "a switch, what puts it on and what it covers"
    );
    assert_eq!(count(&format!("name: Wardrobe/Part/{under}")), 2);
}

#[test]
fn outfits_of_other_heights_cannot_share_a_wardrobe() {
    let (mut document, contents) = changing();
    let first = key("default");
    let outfit = document.outfits.get_mut(&first).unwrap();
    let part = outfit
        .parts
        .values_mut()
        .find(|part| !part.definition.covers.hide.is_empty())
        .unwrap();
    std::sync::Arc::make_mut(part)
        .definition
        .covers
        .floor_offset = Some(0.05);
    let refused = to_unity_package(&document, &contents);
    assert!(matches!(refused, Err(Error::FloorOffsets)));
}
