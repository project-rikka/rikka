use std::sync::Arc;

use animator_garment::{Drape, Garment, GarmentFile, Grip, Origin, Shape, ShapeFile};
use rikka_model_core::ModelFile;
use rikka_model_core::glam::{Vec3, Vec4};

use crate::support::standing_sheet;

fn settled_shape() -> Shape {
    let sheet = standing_sheet();
    let mut shape = Shape::of(&sheet).expect("a shape");
    for (index, position) in shape.positions.iter_mut().enumerate() {
        *position += Vec3::new(0.0, -0.25, index as f32 * 1e-3);
    }
    shape.normals = shape
        .normals
        .iter()
        .enumerate()
        .map(|(index, _)| [Vec3::Y, Vec3::NEG_X, Vec3::Z][index % 3])
        .collect();
    shape.tangents = vec![Vec4::new(0.0, 0.0, -1.0, -1.0); shape.len()];
    shape
}

#[test]
fn settled_shape_round_trips_and_dresses_the_model() {
    let shape = settled_shape();
    let file = ShapeFile::from_shape(&shape);
    let json = serde_json::to_string(&file).expect("encodes");
    let read: ShapeFile = serde_json::from_str(&json).expect("decodes");
    assert_eq!(read.shape().expect("a shape"), shape);
    let mut model = standing_sheet();
    shape.apply(&mut model).expect("fits");
    assert_eq!(model.meshes[0].vertices.positions, shape.positions);
    assert!((model.meshes[0].bounds().max.y - 0.25).abs() < 1e-5);
    let mut short = shape.clone();
    short.positions.pop();
    assert!(short.apply(&mut standing_sheet()).is_err());
}

#[test]
fn damaged_shapes_are_refused() {
    let json = r#"{"vertices":3,"data":"AAAA"}"#;
    let read: ShapeFile = serde_json::from_str(json).expect("decodes");
    assert!(read.shape().is_err());
}

#[test]
fn garment_file_round_trips() {
    let garment = Garment {
        model: ModelFile::new("/scenes/miku.pmx"),
        materials: vec!["スカート".into(), "#3".into()],
        drape: Drape::Hang(Grip {
            width: 0.4,
            depth: 0.05,
        }),
        origin: Origin::Copied,
        hang: Some(Vec3::new(0.0, 0.42, -0.01)),
        shape: Some(Arc::new(settled_shape())),
    };
    let copied = serde_json::to_string(&GarmentFile::from_garment(&garment)).expect("encodes");
    assert!(copied.contains(r#""origin":"copied""#), "{copied}");
    assert!(copied.contains(r#""hang":[0.0,0.42,-0.01]"#), "{copied}");
    let read: GarmentFile = serde_json::from_str(&copied).expect("decodes");
    assert_eq!(read.garment(garment.model.clone()).expect("valid"), garment);
    let unnamed = serde_json::to_string(&GarmentFile::from_garment(&Garment {
        materials: Vec::new(),
        ..garment.clone()
    }))
    .expect("encodes");
    let read: GarmentFile = serde_json::from_str(&unnamed).expect("decodes");
    assert!(read.garment(garment.model.clone()).is_err());
    let lying = serde_json::to_string(&GarmentFile::from_garment(&Garment {
        drape: Drape::Lay,
        origin: Origin::TakenOff,
        hang: None,
        shape: None,
        ..garment.clone()
    }))
    .expect("encodes");
    assert!(lying.contains(r#""mode":"lay""#), "{lying}");
    for absent in ["shape", "origin", "hang"] {
        assert!(!lying.contains(absent), "{lying}");
    }
    let read: GarmentFile = serde_json::from_str(&lying).expect("decodes");
    assert_eq!(
        read.garment(garment.model.clone()).expect("valid").origin,
        Origin::TakenOff
    );
    let broken = copied.replace("0.42", "1e999");
    let refused = serde_json::from_str::<GarmentFile>(&broken)
        .map(|read| read.garment(garment.model.clone()).is_ok());
    assert!(
        !matches!(refused, Ok(true)),
        "a broken hang point is refused"
    );
}
