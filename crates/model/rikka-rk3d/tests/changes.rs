use rikka_model_core::glam::{Vec2, Vec3};
use rikka_polymesh::Domain;
use rikka_rk3d::{
    Document, MeshPlace, ModifierOperation, PatchError, Step, compare, compare_branches,
};
use rikka_test_property::{Source, check};
use serde_json::json;

use crate::support::{element, key, part, sample};

fn torso(document: &mut Document) -> &mut rikka_rk3d::Part {
    document.part_mut(&part("body/torso")).unwrap()
}

#[test]
fn equal_documents_do_not_differ() {
    assert!(compare(&sample(), &sample()).unwrap().is_empty());
}

#[test]
fn repainted_weight_is_the_only_change() {
    let before = sample();
    let mut after = before.clone();
    let weights = torso(&mut after).mesh.weights.as_mut().unwrap();
    weights.values.edit()[0] = 0.5;
    let changes = compare(&before, &after).unwrap();
    assert!(changes.documents.is_empty(), "{:?}", changes.documents);
    let [mesh] = &changes.meshes[..] else {
        panic!("{:?}", changes.meshes);
    };
    let [column] = &mesh.columns[..] else {
        panic!("{:?}", mesh.columns);
    };
    assert_eq!((column.column.as_str(), column.rows.len()), ("weights", 1));
    assert_eq!(column.rows[0].key, [1, 0, 0]);
}

#[test]
fn a_cage_and_its_modifiers_change_on_their_own() {
    let before = sample();
    let mut after = before.clone();
    let skirt = after.part_mut(&part("uniform/skirt")).unwrap();
    let construction = skirt.construction.as_mut().unwrap();
    construction.modifiers[1].operation = ModifierOperation::Subdivide {
        levels: 3,
        smooth: true,
    };
    let changes = compare(&before, &after).unwrap();
    assert!(changes.meshes.is_empty(), "{:?}", changes.meshes);
    let path: String = changes.documents[0].changes[0]
        .path
        .iter()
        .map(Step::to_string)
        .collect();
    assert_eq!(path, ".construction.modifiers[step-1].operation.levels");
    assert_eq!(before.apply(&changes).unwrap(), after);

    let skirt = after.part_mut(&part("uniform/skirt")).unwrap();
    let construction = skirt.construction.as_mut().unwrap();
    construction.cage.positions.edit()[0] += Vec3::Y;
    let changes = compare(&before, &after).unwrap();
    assert_eq!(changes.meshes.len(), 1);
    assert_eq!(changes.meshes[0].mesh, MeshPlace::Cage);
    assert_eq!(before.apply(&changes).unwrap(), after);
    assert_eq!(after.apply(&changes.inverted()).unwrap(), before);
}

#[test]
fn deleted_point_does_not_touch_its_neighbours() {
    let before = sample();
    let mut after = before.clone();
    let mesh = &mut torso(&mut after).mesh;
    let mut polymesh = mesh.to_polymesh();
    let mut keep = vec![true; polymesh.point_count()];
    keep[0] = false;
    polymesh.retain_points(&keep);
    *mesh = mesh.with_edits(&polymesh).unwrap();
    let changes = compare(&before, &after).unwrap();
    let positions = changes.meshes[0]
        .columns
        .iter()
        .find(|column| column.column == "positions")
        .unwrap();
    assert_eq!(positions.rows.len(), 1);
    assert_eq!(before.apply(&changes).unwrap(), after);
}

#[test]
fn list_edits_name_their_items() {
    let before = sample();
    let mut after = before.clone();
    after.body.skeleton.bones[1].name = "頭".to_owned();
    after.body.skeleton.bones.swap(1, 2);
    let changes = compare(&before, &after).unwrap();
    let paths: Vec<Vec<Step>> = changes.documents[0]
        .changes
        .iter()
        .map(|change| change.path.clone())
        .collect();
    assert_eq!(
        paths,
        [
            vec![
                Step::Field("bones".to_owned()),
                Step::Item("head".to_owned()),
                Step::Field("name".to_owned()),
            ],
            vec![Step::Field("bones".to_owned()), Step::Order],
        ]
    );
    assert_eq!(changes.documents[0].changes[0].after, Some(json!("頭")));
    assert_eq!(before.apply(&changes).unwrap(), after);
}

type Edits = Vec<(u8, usize)>;

fn edits(source: &mut Source) -> Edits {
    source.vec(1..=5, |source| (source.int(0..=12u8), source.below(1000)))
}

fn edit(document: &mut Document, edits: &Edits) {
    for &(kind, seed) in edits {
        match kind {
            0 => {
                let positions = &mut torso(document).mesh.positions;
                let at = seed % positions.len();
                positions.edit()[at] += Vec3::splat((1 + seed % 9) as f32 * 0.1);
            }
            1 => {
                let mesh = &mut torso(document).mesh;
                let mut polymesh = mesh.to_polymesh();
                let mut keep = vec![true; polymesh.face_count()];
                if keep.len() > 2 {
                    let at = seed % keep.len();
                    keep[at] = false;
                }
                polymesh.retain_faces(&keep);
                *mesh = mesh.with_edits(&polymesh).unwrap();
            }
            2 => {
                let mesh = &mut torso(document).mesh;
                let mut polymesh = mesh.to_polymesh();
                polymesh.push_interpolated(Domain::Point, &[(0, 0.5), (1, 0.5)]);
                *mesh = mesh.with_edits(&polymesh).unwrap();
            }
            3 => {
                let map = &mut torso(document).mesh.uv_maps[0].values;
                let at = seed % map.len();
                map.edit()[at] += Vec2::ONE;
            }
            4 => {
                let morphs = &mut torso(document).mesh.morphs;
                if morphs.len() > 1 {
                    morphs.swap(0, 1);
                }
            }
            5 => document.info.name.push('x'),
            6 => {
                let tie = part("uniform/tie");
                let uniform = document.outfits.get_mut(&key("uniform")).unwrap();
                if !uniform.definition.optional.remove(&tie) {
                    uniform.definition.optional.insert(tie);
                }
            }
            7 => {
                let skirt = document.part_mut(&part("uniform/skirt")).unwrap();
                skirt.definition.layer += 1;
                let weights = skirt.mesh.weights.as_mut().unwrap();
                if !weights.joints.contains(&element("body#head")) {
                    weights.joints.insert(0, element("body#head"));
                    for bone in weights.bones.edit().iter_mut() {
                        *bone += 1;
                    }
                }
            }
            8 => {
                let copy = part("summer/extra");
                if document.part(&copy).is_none() {
                    document.copy_part(&part("uniform/skirt"), &copy).unwrap();
                } else {
                    document.remove_part(&copy).unwrap();
                }
            }
            9 => {
                document
                    .body
                    .materials
                    .images
                    .get_mut(&key("cloth"))
                    .unwrap()
                    .bytes = b"\x89PNG\r\n\x1a\nother".as_slice().into();
            }
            10 => {
                torso(document)
                    .mesh
                    .regions
                    .get_mut(&key("chest"))
                    .unwrap()
                    .faces = Vec::new().into();
            }
            11 => {
                let mesh = &mut torso(document).mesh;
                let mut polymesh = mesh.to_polymesh();
                let pins = polymesh.uv_pins_mut("base");
                if !pins.is_empty() {
                    let at = seed % pins.len();
                    pins[at] = !pins[at];
                }
                *mesh = mesh.with_edits(&polymesh).unwrap();
            }
            _ => document.body.skeleton.bones[2].translation += Vec3::X,
        }
    }
}

#[test]
fn changes_apply_and_lead_back() {
    let base = sample();
    let pair = |source: &mut Source| (edits(source), edits(source));
    check(pair, |(first, second)| {
        let mut before = base.clone();
        edit(&mut before, &first);
        let mut after = before.clone();
        edit(&mut after, &second);
        let changes = compare(&before, &after).unwrap();
        let patched = before.apply(&changes).unwrap();
        assert_eq!(patched.fingerprint().unwrap(), after.fingerprint().unwrap());
        let restored = after.apply(&changes.inverted()).unwrap();
        assert_eq!(
            restored.fingerprint().unwrap(),
            before.fingerprint().unwrap()
        );
    });
}

#[test]
fn changes_apply_beside_unrelated_edits() {
    let base = sample();
    let mut ours = base.clone();
    ours.info.name = "ours".to_owned();
    torso(&mut ours).mesh.positions.edit()[7] += Vec3::X;
    let mut theirs = base.clone();
    torso(&mut theirs).mesh.positions.edit()[3] += Vec3::Y;
    let changes = compare(&base, &theirs).unwrap();
    let joined = ours.apply(&changes).unwrap();
    let positions = &joined.part(&part("body/torso")).unwrap().mesh.positions;
    let old = &base.part(&part("body/torso")).unwrap().mesh.positions;
    assert_eq!(positions[7], old[7] + Vec3::X);
    assert_eq!(positions[3], old[3] + Vec3::Y);
    assert_eq!(joined.info.name, "ours");

    torso(&mut ours).mesh.positions.edit()[3] += Vec3::X;
    let refused = ours.apply(&changes);
    assert!(matches!(refused, Err(PatchError::Conflict { .. })));
}

#[test]
fn branches_join_with_new_points_on_both_sides() {
    let base = sample();
    let grown = |by: f32| {
        let mut branch = base.clone();
        let mesh = &mut torso(&mut branch).mesh;
        let mut polymesh = mesh.to_polymesh();
        polymesh.push_interpolated(Domain::Point, &[(0, by), (1, 1.0 - by)]);
        *mesh = mesh.with_edits(&polymesh).unwrap();
        branch
    };
    let (mut ours, mut theirs) = (grown(0.25), grown(0.75));
    ours.info.name = "same".to_owned();
    theirs.info.name = "same".to_owned();
    let branches = compare_branches(&base, &ours, &theirs).unwrap();
    assert!(branches.conflicts.is_empty(), "{:?}", branches.conflicts);
    let joined = ours.apply(&branches.theirs).unwrap();
    let count = |document: &Document| {
        document
            .part(&part("body/torso"))
            .unwrap()
            .mesh
            .point_count()
    };
    assert_eq!(count(&joined), count(&base) + 2);

    theirs.info.name = "other".to_owned();
    let branches = compare_branches(&base, &ours, &theirs).unwrap();
    assert_eq!(branches.conflicts[0].place, "model.json.name");
}
