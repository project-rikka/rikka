use animator_prop::{Board, BuiltinModel, Error, PropKind, PropSetting};
use rikka_model_core::glam::{Vec2, Vec3};

#[test]
fn a_board_is_one_double_sided_quad_standing_on_its_bottom_edge() {
    let model = BuiltinModel::Board(Board {
        width: 2.0,
        height: 0.5,
    })
    .model();
    let [mesh] = model.meshes.as_slice() else {
        panic!("one mesh: {:?}", model.meshes.len());
    };
    assert_eq!(mesh.indices.len(), 6);
    let bounds = mesh.bounds();
    assert!(bounds.min.abs_diff_eq(Vec3::new(-1.0, 0.0, 0.0), 1e-6));
    assert!(bounds.max.abs_diff_eq(Vec3::new(1.0, 0.5, 0.0), 1e-6));
    let uvs = &mesh.vertices.uvs;
    assert!(uvs.contains(&Vec2::ZERO) && uvs.contains(&Vec2::ONE));
    let [material] = model.materials.as_slice() else {
        panic!("one material");
    };
    assert_eq!(material.name, Board::MATERIAL);
    assert!(material.double_sided);
}

#[test]
fn builtin_descriptions_round_trip_and_refuse_bad_sizes() {
    let board = BuiltinModel::Board(Board::default());
    let text = serde_json::to_string(&board).expect("writes");
    assert_eq!(text, r#"{"shape":"board","width":1.6,"height":0.9}"#);
    let back: BuiltinModel = serde_json::from_str(&text).expect("reads");
    assert_eq!(back, board);
    let flat = BuiltinModel::Board(Board {
        width: 1.0,
        height: 0.0,
    });
    assert!(matches!(
        flat.validate(),
        Err(Error::InvalidBuiltin("board"))
    ));
}

#[test]
fn cameras_key_a_lens_instead_of_a_scale() {
    assert!(PropKind::Camera.settings().contains(&PropSetting::Fov));
    assert!(!PropKind::Camera.settings().contains(&PropSetting::Scale));
    assert!(!PropKind::Accessory.settings().contains(&PropSetting::Fov));
    assert!(PropKind::Camera.attaches() && !PropKind::Camera.is_drawn());
}
