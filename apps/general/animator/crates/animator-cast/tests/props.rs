use std::sync::Arc;

use animator_cast::{CameraView, Cast, Prop, Shot, Subject};
use animator_prop::{Board, BuiltinModel, Error, Holder, PropKind, PropLevels};
use rikka_model::Model;
use rikka_model::glam::{Mat4, Quat, Vec3, Vec4Swizzles};

fn prop(kind: PropKind, name: &str) -> Arc<Prop> {
    Arc::new(Prop::load(kind, name.to_owned(), Model::default(), None, None).prop)
}

#[test]
fn props_follow_figures_and_dropping_an_item_picks_a_neighbour() {
    let mut cast = Cast::default();
    let ribbon = prop(PropKind::Accessory, "Ribbon");
    let camera = Arc::new(Prop::camera("Camera".to_owned()));
    cast.place_item(Arc::clone(&ribbon));
    cast.place_item(Arc::clone(&camera));
    cast.set_stage(Some(prop(PropKind::Stage, "Hall")));
    assert_eq!(
        cast.subjects(),
        [
            Subject::Stage,
            Subject::Item(ribbon.id),
            Subject::Item(camera.id),
            Subject::Camera,
            Subject::Look,
            Subject::Wind,
        ]
    );
    assert_eq!(cast.items_of(PropKind::Camera).count(), 1);
    assert_eq!(cast.drop_item(ribbon.id), Some(Subject::Item(camera.id)));
    assert_eq!(cast.drop_item(camera.id), Some(Subject::Stage));
}

#[test]
fn item_names_stay_unique_so_holders_and_cuts_can_name_them() {
    let mut cast = Cast::default();
    assert_eq!(cast.unique_item_name("Camera"), "Camera");
    cast.place_item(Arc::new(Prop::camera("Camera".to_owned())));
    assert_eq!(cast.unique_item_name("Camera"), "Camera 2");
    cast.place_item(Arc::new(Prop::camera("Camera 2".to_owned())));
    assert_eq!(cast.unique_item_name("Camera"), "Camera 3");
    assert!(cast.item_named("Camera 2").is_some());
}

#[test]
fn the_cast_refuses_holders_that_loop_back() {
    let mut cast = Cast::default();
    let board = Prop::builtin(
        "Screen".to_owned(),
        BuiltinModel::Board(Board::default()),
        None,
    )
    .prop;
    let mut camera = Prop::camera("Phone camera".to_owned());
    camera.motion.anchor = Some(Holder::item("Screen", None));
    let (board_id, camera_id) = (board.id, camera.id);
    cast.place_item(Arc::new(board));
    cast.place_item(Arc::new(camera));
    assert!(matches!(
        cast.admits(board_id, &Holder::item("Phone camera", None)),
        Err(Error::Cycle { .. })
    ));
    assert!(
        cast.admits(camera_id, &Holder::item("Screen", Some("Board".to_owned())))
            .is_ok()
    );
    let rebuilt = cast
        .item(board_id)
        .expect("placed")
        .prop
        .rebuilt(BuiltinModel::Board(Board {
            width: 0.07,
            height: 0.15,
        }));
    assert_eq!(rebuilt.id, board_id, "resizing keeps the item");
    assert!(rebuilt.model.meshes[0].bounds().max.y > 0.149);
}

#[test]
fn a_camera_item_looks_down_its_negative_z_with_its_lens() {
    let levels = PropLevels {
        x: 1.0,
        y: 1.5,
        z: 4.0,
        yaw: 90.0,
        scale: 3.0,
        fov: 60.0,
        ..PropLevels::default()
    };
    let view = CameraView::new(levels.transform(), levels.fov);
    assert!(view.eye().abs_diff_eq(Vec3::new(1.0, 1.5, 4.0), 1e-5));
    assert!(
        view.ahead().abs_diff_eq(Vec3::NEG_X, 1e-5),
        "a quarter turn left looks along -X: {}",
        view.ahead()
    );
    let ahead = view.view() * Vec3::new(-1.0, 1.5, 4.0).extend(1.0);
    assert!(
        ahead.xyz().abs_diff_eq(Vec3::new(0.0, 0.0, -2.0), 1e-5),
        "scale never stretches the view: {ahead}"
    );
    let clip = view.camera(2.0).view_projection() * Vec3::new(-3.0, 1.5, 4.0).extend(1.0);
    assert!(
        clip.x.abs() < 1e-4 && clip.y.abs() < 1e-4,
        "the centre projects to the middle"
    );
    let corners = view.frustum(2.0, 1.0);
    let half_height = (30.0_f32).to_radians().tan();
    assert!(corners[0].abs_diff_eq(
        Vec3::new(0.0, 1.5 + half_height, 4.0 + 2.0 * half_height),
        1e-4
    ));
    let edge = view.camera(2.0).view_projection() * corners[0].extend(1.0);
    assert!(
        ((edge.y / edge.w).abs() - 1.0).abs() < 1e-4,
        "the frustum touches the top edge of the picture"
    );
    let held = Shot::seen_through(&view);
    assert!(held.eye(None).abs_diff_eq(view.eye(), 1e-4));
    assert!((held.fov() - view.fov()).abs() < 1e-6);
}

#[test]
fn levels_take_the_placement_of_a_view() {
    let placement = Mat4::from_rotation_translation(
        Quat::from_rotation_y(0.5) * Quat::from_rotation_x(-0.25),
        Vec3::new(0.5, 1.2, 3.0),
    );
    let levels = PropLevels::default().placed_at(placement);
    assert!(levels.placement().abs_diff_eq(placement, 1e-5));
    assert_eq!(levels.scale, 1.0);
}
