use glam::Vec3;
use rikka_mesh_modifiers::{
    Armature, Bevel, Boolean, Displace, Error, Mirror, Modifier, NoteKind, ObjectRef, Purpose,
    Shrinkwrap, SkipReason, Subdivision, apply, apply_as_shape_key, cage_index, evaluate,
};
use rikka_polymesh::ShapeKey;

use crate::support::{Scene, cube, moved};

fn separate_cube() -> rikka_polymesh::Polymesh {
    moved(cube(), Vec3::new(1.5, 0.0, 0.0), Vec3::ONE)
}

fn mirror() -> Mirror {
    Mirror {
        use_mirror_merge: false,
        ..Mirror::default()
    }
}

#[test]
fn cage_stops_at_last_on_cage_modifier() {
    let cube = separate_cube();
    let mut first = Modifier::new("Mirror", mirror());
    first.show_on_cage = true;
    let stack = [first, Modifier::new("Subdivision", Subdivision::default())];
    assert_eq!(cage_index(&stack), Some(0));
    let cage = evaluate(&cube, &stack, &Scene::default(), Purpose::EditCage);
    assert_eq!(cage.mesh.face_count(), 12);
    let edit = evaluate(&cube, &stack, &Scene::default(), Purpose::EditMode);
    assert_eq!(edit.mesh.face_count(), 48);

    let unmappable = [Modifier::new("Bevel", Bevel::default()), stack[0].clone()];
    assert_eq!(cage_index(&unmappable), None);
}

#[test]
fn subdivision_maps_children_to_cage() {
    let cube = cube();
    let stack = [Modifier::new("Subdivision", Subdivision::default())];
    let evaluated = evaluate(&cube, &stack, &Scene::default(), Purpose::Viewport);
    let origins = &evaluated.origins;
    assert_eq!(origins.points.len(), 26);
    for (point, origin) in origins.points.iter().enumerate() {
        let expected = (point < 8).then_some(point as u32);
        assert_eq!(*origin, expected, "point {point}");
    }
    let control = evaluated
        .control_edges
        .expect("optimal display marks cage edges");
    for (edge, &[a, b]) in evaluated.mesh.edges.iter().enumerate() {
        match origins.edges[edge] {
            Some(parent) => {
                assert!(control[edge], "edge {edge}");
                let cage = cube.edges[parent as usize];
                let touches = |point: u32| cage.contains(&point) || point >= 8;
                assert!(
                    touches(a) && touches(b),
                    "edge {edge} lies on cage edge {parent}"
                );
            }
            None => assert!(!control[edge], "edge {edge}"),
        }
    }
    let faces: Vec<Option<u32>> = (0..24).map(|face| Some(face / 4)).collect();
    assert_eq!(origins.faces, faces);
}

#[test]
fn scene_kinds_and_missing_references_are_skipped() {
    let cube = cube();
    let stack = [
        Modifier::new("Armature", Armature::default()),
        Modifier::new(
            "Armature",
            Armature {
                object: Some(ObjectRef::new(0)),
                ..Armature::default()
            },
        ),
        Modifier::new("Boolean", Boolean::default()),
        Modifier::new("Shrinkwrap", Shrinkwrap::default()),
    ];
    let evaluated = evaluate(&cube, &stack, &Scene::default(), Purpose::Viewport);
    let kinds: Vec<NoteKind> = evaluated
        .notes
        .iter()
        .map(|note| note.kind.clone())
        .collect();
    assert_eq!(
        kinds,
        vec![
            NoteKind::Skipped(SkipReason::MissingObject),
            NoteKind::Skipped(SkipReason::SceneEvaluated),
            NoteKind::Skipped(SkipReason::MissingObject),
            NoteKind::Skipped(SkipReason::MissingObject),
        ]
    );
    assert_eq!(evaluated.mesh.positions, cube.positions);
}

#[test]
fn apply_follows_blender_rules() {
    let scene = Scene::default();
    let mut cube = separate_cube();
    apply(&mut cube, &Modifier::new("Mirror", mirror()), &scene).expect("mirror applies");
    assert_eq!(cube.point_count(), 16);

    let mut keyed = separate_cube();
    keyed
        .shape_keys
        .add(ShapeKey::new("Basis", keyed.positions.clone()));
    let refused = apply(&mut keyed, &Modifier::new("Mirror", mirror()), &scene);
    assert!(matches!(refused, Err(Error::ShapeKeys { .. })));

    let displace = Modifier::new("Displace", Displace::default());
    let mut plain = separate_cube();
    let key = apply_as_shape_key(&mut plain, &displace, &scene).expect("displace deforms");
    assert_eq!(key, 1);
    assert_eq!(plain.shape_keys.keys[0].positions, plain.positions);
    assert_ne!(plain.shape_keys.keys[1].positions, plain.positions);

    let not_deforming = apply_as_shape_key(&mut plain, &Modifier::new("Mirror", mirror()), &scene);
    assert!(matches!(not_deforming, Err(Error::NotDeforming { .. })));
    let disabled = apply(
        &mut plain,
        &Modifier::new("Shrinkwrap", Shrinkwrap::default()),
        &scene,
    );
    assert!(matches!(disabled, Err(Error::Disabled { .. })));
}
