use std::sync::Arc;

use glam::Vec3;
use rikka_model_core::PartSlot;
use rikka_polymesh::{Influence, Polymesh, ShapeKey, VertexGroup};
use rikka_rk3d::{
    Axes, Combination, Construction, Document, ElementRef, Key, Lineage, Material, Mesh, ModelId,
    ModelInfo, ModelKind, Modifier, ModifierOperation, Owner, Part, PartDefinition, PartMaterial,
    PartRef,
};
use rikka_rk3d_build::{is_outdated, rebuild};

const ACROSS: Axes = Axes {
    x: true,
    y: false,
    z: false,
};
const NONE: Axes = Axes {
    x: false,
    y: false,
    z: false,
};

fn place(name: &str) -> PartRef {
    PartRef::new(Owner::Body, Key::new(name).unwrap())
}

fn cube(low: Vec3, high: Vec3) -> Polymesh {
    let corner = |index: usize| {
        let pick = |bit: usize, low: f32, high: f32| if index & bit == 0 { low } else { high };
        Vec3::new(
            pick(1, low.x, high.x),
            pick(2, low.y, high.y),
            pick(4, low.z, high.z),
        )
    };
    let faces = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    Polymesh::from_polygons((0..8).map(corner).collect(), faces)
}

fn sheet() -> Polymesh {
    let points = vec![Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y];
    let mut mesh = Polymesh::from_polygons(points, [[0, 1, 2, 3]]);
    mesh.vertex_groups.groups = vec![VertexGroup::new("body#arm-l")];
    let rows = (0..4).map(|point| Influence {
        group: 0,
        weight: if point == 1 { 1.0 } else { 0.5 },
    });
    for row in rows {
        mesh.vertex_groups.weights.push_row([row]);
    }
    mesh
}

fn document(parts: Vec<(&str, Polymesh, Vec<ModifierOperation>)>) -> Document {
    let mut document = Document::new(ModelInfo::new(ModelId([1; 16]), ModelKind::Prop, "Thing"));
    let paint = Key::new("paint").unwrap();
    let materials = &mut document.body.materials.materials;
    materials.insert(paint.clone(), Material::new("Paint"));
    for (index, (name, mesh, operations)) in parts.into_iter().enumerate() {
        let seed = index as u8 * 2;
        let mut definition = PartDefinition::new(name, PartSlot::Other);
        definition.materials = vec![PartMaterial {
            key: paint.clone(),
            material: ElementRef::body(paint.clone()),
        }];
        let cage = Mesh::from_polymesh(&mesh, Lineage([seed + 1; 16]));
        let mut part = Part::new(definition, cage.separated(Lineage([seed + 2; 16])));
        if !operations.is_empty() {
            let modifiers = operations.into_iter().enumerate();
            part.construction = Some(Construction {
                cage,
                modifiers: modifiers
                    .map(|(at, operation)| Modifier {
                        key: Key::new(format!("step-{at}")).unwrap(),
                        name: "Step".to_owned(),
                        enabled: true,
                        operation,
                    })
                    .collect(),
                built: None,
            });
        }
        let parts = &mut document.body.parts;
        parts.insert(Key::new(name).unwrap(), Arc::new(part));
    }
    document
}

fn partner(_: &PartRef, joint: &str) -> Option<String> {
    match joint {
        "body#arm-l" => Some("body#arm-r".to_owned()),
        "body#arm-r" => Some("body#arm-l".to_owned()),
        _ => None,
    }
}

fn mirror() -> ModifierOperation {
    ModifierOperation::Mirror {
        axes: ACROSS,
        cut: NONE,
        flipped: NONE,
        merge: Some(0.001),
    }
}

fn cage<'a>(document: &'a mut Document, name: &str) -> &'a mut Mesh {
    let part = document.part_mut(&place(name)).unwrap();
    &mut part.construction.as_mut().unwrap().cage
}

#[test]
fn a_mirrored_half_joins_in_the_middle_and_follows_the_other_bones() {
    let mut document = document(vec![("sheet", sheet(), vec![mirror()])]);
    let rebuilt = rebuild(&mut document, &partner).unwrap();
    assert_eq!(rebuilt.parts, [place("sheet")]);
    assert!(rebuilt.notes.is_empty(), "{:?}", rebuilt.notes);
    let mesh = &document.part(&place("sheet")).unwrap().mesh;
    assert_eq!((mesh.point_count(), mesh.face_count()), (6, 2));
    let weights = mesh.weights.as_ref().unwrap();
    let names: Vec<String> = weights.joints.iter().map(ToString::to_string).collect();
    let held = |at: Vec3| -> Vec<(String, f32)> {
        let point = mesh.positions.iter().position(|&held| held == at).unwrap();
        let row = weights.row(point);
        row.map(|(joint, weight)| (names[usize::from(joint)].clone(), weight))
            .collect()
    };
    assert_eq!(held(Vec3::X), [("body#arm-l".to_owned(), 1.0)]);
    assert_eq!(held(Vec3::NEG_X), [("body#arm-r".to_owned(), 1.0)]);
}

#[test]
fn ids_stay_while_the_shape_moves_and_only_changes_are_built() {
    let mut document = document(vec![("sheet", sheet(), vec![mirror()])]);
    rebuild(&mut document, &partner).unwrap();
    assert!(rebuild(&mut document, &partner).unwrap().parts.is_empty());
    let before = document.part(&place("sheet")).unwrap().mesh.clone();
    cage(&mut document, "sheet").positions.edit()[1].x = 2.0;
    assert!(is_outdated(&document, &place("sheet"), &partner).unwrap());
    rebuild(&mut document, &partner).unwrap();
    let after = &document.part(&place("sheet")).unwrap().mesh;
    assert_eq!(
        (&before.points, &before.faces),
        (&after.points, &after.faces)
    );
    assert_eq!(before.lineage, after.lineage);
    assert!(after.positions.contains(&Vec3::new(-2.0, 0.0, 0.0)));
}

#[test]
fn a_part_follows_the_parts_it_is_made_from() {
    let cut = ModifierOperation::Combine {
        part: place("cutter"),
        how: Combination::Difference,
    };
    let mut document = document(vec![
        ("block", cube(Vec3::ZERO, Vec3::ONE), vec![cut]),
        (
            "cutter",
            cube(Vec3::splat(0.5), Vec3::splat(1.5)),
            vec![ModifierOperation::Subdivide {
                levels: 1,
                smooth: false,
            }],
        ),
    ]);
    let rebuilt = rebuild(&mut document, &partner).unwrap();
    assert_eq!(rebuilt.parts, [place("cutter"), place("block")]);
    let volume = |document: &Document| {
        let mesh = document.part(&place("block")).unwrap().mesh.to_polymesh();
        let triangles = mesh.triangulate().points(&mesh);
        let volume = |[a, b, c]: [u32; 3]| {
            let at = |point: u32| mesh.positions[point as usize];
            at(a).dot(at(b).cross(at(c))) / 6.0
        };
        triangles.into_iter().map(volume).sum::<f32>()
    };
    assert!((volume(&document) - 0.875).abs() < 1e-4);
    for position in cage(&mut document, "cutter").positions.edit().iter_mut() {
        *position += Vec3::splat(5.0);
    }
    rebuild(&mut document, &partner).unwrap();
    assert!((volume(&document) - 1.0).abs() < 1e-4);
}

#[test]
fn morphs_are_built_like_the_shape() {
    let mut mesh = cube(Vec3::ZERO, Vec3::ONE);
    mesh.shape_keys
        .add(ShapeKey::new("Basis", mesh.positions.clone()));
    let wide = mesh
        .positions
        .iter()
        .map(|at| *at * Vec3::new(2.0, 1.0, 1.0));
    mesh.shape_keys.add(ShapeKey::new("wide", wide.collect()));
    let round = ModifierOperation::Subdivide {
        levels: 2,
        smooth: true,
    };
    let mut document = document(vec![("ball", mesh, vec![round])]);
    let rebuilt = rebuild(&mut document, &partner).unwrap();
    assert!(rebuilt.notes.is_empty(), "{:?}", rebuilt.notes);
    let mesh = &document.part(&place("ball")).unwrap().mesh;
    let shape = &mesh.morph("wide").unwrap().shape;
    assert!(!shape.points.is_empty());
    for (&id, delta) in shape.points.iter().zip(shape.positions.iter()) {
        let at = mesh.positions[mesh.point_index(id).unwrap()];
        assert!(delta.distance(Vec3::new(at.x, 0.0, 0.0)) < 1e-5);
    }
    assert!(document.validate().is_empty(), "{}", document.validate());
}
