use std::collections::BTreeMap;
use std::sync::Arc;

use glam::Vec3;
use modeler_figure::{Bones, posed, sections, turned, worn};
use rikka_model_core::{Bounds, HumanBone, PartSlot};
use rikka_polymesh::Polymesh;
use rikka_rk3d::{
    Bone, Document, ElementRef, Key, Lineage, Mesh, ModelId, ModelInfo, ModelKind, Owner, Part,
    PartDefinition, PartRef, Pose, Weights,
};

fn key(text: &str) -> Key {
    Key::new(text).unwrap()
}

fn bone(name: &str, parent: Option<&str>, at: Vec3, human: HumanBone) -> Bone {
    let parent = parent.map(|parent| ElementRef::body(key(parent)));
    Bone {
        translation: at,
        human: Some(human),
        ..Bone::new(key(name), name, parent)
    }
}

fn arm() -> Document {
    let info = ModelInfo::new(ModelId([1; 16]), ModelKind::Character, "Arm");
    let mut document = Document::new(info);
    document.body.skeleton.bones = vec![
        bone(
            "arm-l",
            None,
            Vec3::new(0.2, 1.0, 0.0),
            HumanBone::LeftUpperArm,
        ),
        bone(
            "arm-r",
            None,
            Vec3::new(-0.2, 1.0, 0.0),
            HumanBone::RightUpperArm,
        ),
        bone("hand-l", Some("arm-l"), Vec3::X, HumanBone::LeftHand),
    ];
    let square = |x: f32| {
        [[-0.1, -0.1], [0.1, -0.1], [0.1, 0.1], [-0.1, 0.1]]
            .map(|[y, z]: [f32; 2]| Vec3::new(x, 1.0 + y, z))
    };
    let points: Vec<Vec3> = square(0.2).into_iter().chain(square(2.2)).collect();
    let faces = (0..4u32).map(|side| {
        let next = (side + 1) % 4;
        [side, next, next + 4, side + 4]
    });
    let mut mesh = Mesh::from_polymesh(&Polymesh::from_polygons(points, faces), Lineage([2; 16]));
    mesh.weights = Some(Weights::from_rows(
        vec![
            ElementRef::body(key("arm-l")),
            ElementRef::body(key("hand-l")),
        ],
        (0..8).map(|point| vec![(u16::from(point >= 4), 1.0)]),
    ));
    let place = PartRef::new(Owner::Body, key("sleeve"));
    document.body.definition.wear.insert(place.clone());
    document.body.parts.insert(
        place.part,
        Arc::new(Part::new(
            PartDefinition::new("Sleeve", PartSlot::Body),
            mesh,
        )),
    );
    document
}

#[test]
fn a_raised_arm_takes_its_surface_and_bones_along() {
    let document = arm();
    let bones = Bones::of(&document);
    let left = bones.named("leftUpperArm", None).unwrap();
    let pose = Pose {
        name: "Up".to_owned(),
        role: None,
        check: true,
        bones: BTreeMap::from([(
            left.clone(),
            turned(&bones, &left, Vec3::new(0.0, 0.0, 90.0)).unwrap(),
        )]),
        shapes: BTreeMap::new(),
        expressions: BTreeMap::new(),
    };
    let raised = posed(&document, None, &pose).unwrap();
    let hand = Bones::of(&raised);
    let hand = hand.get(&ElementRef::body(key("hand-l"))).unwrap().head();
    assert!(hand.distance(Vec3::new(0.2, 2.0, 0.0)) < 1e-5, "{hand}");
    let surface = &worn(&raised, None).unwrap()[0];
    let Bounds {
        min: low,
        max: high,
    } = Bounds::from_points(surface.positions.iter().copied());
    assert!((high.y - 3.0).abs() < 1e-5 && low.x > 0.09, "{low} {high}");
}

#[test]
fn bones_find_the_other_side() {
    let document = arm();
    let bones = Bones::of(&document);
    let partner = bones.partner(&ElementRef::body(key("arm-l"))).unwrap();
    assert_eq!(partner.to_string(), "body#arm-r");
    assert!(bones.partner(&ElementRef::body(key("hand-l"))).is_none());
}

#[test]
fn a_section_measures_the_loop_it_cuts() {
    let document = arm();
    let surface = &worn(&document, None).unwrap()[0];
    let section = &sections(&surface.positions, &surface.triangles, 0, &[1.0])[0];
    let [ring] = &section.loops[..] else {
        panic!("one loop, not {}", section.loops.len());
    };
    assert!(ring.closed);
    assert!((ring.length - 0.8).abs() < 1e-4);
    assert!(((ring.high - ring.low).y - 0.2).abs() < 1e-5);
}
