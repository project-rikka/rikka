use std::sync::Arc;

use glam::{Mat4, Vec2, Vec3, Vec4};
use modeler_session::{
    Along, Area, Delete, Ground, Hold, Kind, Lay, Manner, Merge, Modal, Operation, Readout,
    Session, Sight, Transform,
};
use rikka_mesh_edit::{Element, SelectAction, SelectMode};
use rikka_model_core::PartSlot;
use rikka_polymesh::Polymesh;
use rikka_rk3d::{
    Document, Key, Lineage, Mesh, ModelId, ModelInfo, ModelKind, Owner, Part, PartDefinition,
    PartRef,
};
use rikka_spatial::{ClipSpace, NdcDepth, NdcY, View, Viewport};

const SIZE: f32 = 400.0;

fn place() -> PartRef {
    PartRef::new(Owner::Body, Key::new("box").unwrap())
}

/// A box from -1 to 1 whose sides have three by three faces.
fn document() -> Document {
    let mut points: Vec<Vec3> = Vec::new();
    let mut faces: Vec<[u32; 4]> = Vec::new();
    let mut point = |at: Vec3| match points.iter().position(|known| known.distance(at) < 1e-4) {
        Some(known) => known as u32,
        None => {
            points.push(at);
            points.len() as u32 - 1
        }
    };
    for normal in [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ] {
        let across = Vec3::new(normal.y, normal.z, normal.x);
        let up = normal.cross(across);
        for row in 0..3 {
            for column in 0..3 {
                let at = |column: i32, row: i32| {
                    let step = |index: i32| index as f32 * 2.0 / 3.0 - 1.0;
                    normal + across * step(column) + up * step(row)
                };
                faces.push([
                    point(at(column, row)),
                    point(at(column + 1, row)),
                    point(at(column + 1, row + 1)),
                    point(at(column, row + 1)),
                ]);
            }
        }
    }
    let mesh = Polymesh::from_polygons(points, faces);
    let mut document = Document::new(ModelInfo::new(ModelId([1; 16]), ModelKind::Prop, "Box"));
    let part = Part::new(
        PartDefinition::new("Box", PartSlot::Other),
        Mesh::from_polymesh(&mesh, Lineage([1; 16])),
    );
    document.body.parts.insert(place().part, Arc::new(part));
    document
}

fn session(mode: SelectMode) -> Session {
    Session::new(&document(), &place(), mode).unwrap()
}

/// Looks at the box from 10 metres before it, 100 pixels to the metre.
fn front() -> View {
    let lens = Mat4::from_cols(
        Vec4::new(0.5, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 0.5, 0.0, 0.0),
        Vec4::new(0.0, 0.0, -0.05, 0.0),
        Vec4::new(0.0, 0.0, 0.5, 1.0),
    );
    let ground = ClipSpace {
        y: NdcY::Up,
        depth: NdcDepth::ZeroToOne,
    };
    let screen = Viewport::new(Vec2::ZERO, Vec2::splat(SIZE));
    View::new(lens, screen, ground).unwrap()
}

fn front_face(session: &Session) -> Element {
    let sight = Sight::new(session.mesh(), front(), false);
    sight
        .element(Vec2::splat(SIZE / 2.0), SelectMode::FACE)
        .unwrap()
}

fn shift(by: Vec3) -> Operation {
    Operation::Transform(Transform {
        shift: by,
        ..Transform::around(Vec3::ZERO)
    })
}

fn picked(session: &Session) -> [usize; 3] {
    let mesh = session.mesh();
    [
        mesh.verts()
            .filter(|&vert| mesh.is_vert_selected(vert))
            .count(),
        mesh.edges()
            .filter(|&edge| mesh.is_edge_selected(edge))
            .count(),
        mesh.faces()
            .filter(|&face| mesh.is_face_selected(face))
            .count(),
    ]
}

#[test]
fn a_click_takes_what_is_in_front() {
    let session = session(SelectMode::FACE);
    let mesh = session.mesh();
    let Element::Face(face) = front_face(&session) else {
        panic!("a face");
    };
    assert!(mesh.face_normal(face).distance(Vec3::Z) < 1e-4);

    let corner = Vec2::new(200.0 + 100.0 / 3.0 + 3.0, 200.0 - 100.0 / 3.0);
    let sight = Sight::new(mesh, front(), false);
    let vert = sight.vert(corner).unwrap();
    assert!(
        mesh.position(vert)
            .distance(Vec3::new(1.0 / 3.0, 1.0 / 3.0, 1.0))
            < 1e-4
    );
    assert_eq!(sight.vert(Vec2::new(5.0, 5.0)), None);

    let whole = Area::Box(Vec2::ZERO, Vec2::splat(SIZE));
    let seen = sight.within(&whole, SelectMode::VERT).len();
    let through = Sight::new(mesh, front(), true);
    let every = through.within(&whole, SelectMode::VERT).len();
    assert_eq!((seen, every), (16, 56));
}

#[test]
fn an_extrusion_can_be_adjusted_and_taken_back() {
    let mut session = session(SelectMode::FACE);
    let face = front_face(&session);
    session.pick(Ground::Model, Some(face), false);
    let extrude = |height: f32| Operation::Extrude {
        height,
        shift: Vec3::ZERO,
        individual: false,
    };
    session.run(extrude(0.5)).unwrap();
    assert_eq!(session.mesh().face_count(), 54 + 4);
    assert_eq!(picked(&session)[2], 1);
    session.adjust(extrude(2.0)).unwrap();
    assert_eq!(session.mesh().face_count(), 54 + 4);
    let (at, normal) = session.middle(Ground::Model).unwrap();
    assert!(at.distance(Vec3::Z * 3.0) < 1e-4 && normal.distance(Vec3::Z) < 1e-4);
    session.cancel();
    assert_eq!(session.mesh().face_count(), 54);
    assert!(session.last().is_none());
}

#[test]
fn moves_reach_across_the_middle_and_fade() {
    let mut session = session(SelectMode::VERT);
    let at = Vec3::new(1.0, 1.0, 1.0);
    let corner = session
        .mesh()
        .verts()
        .find(|&vert| session.mesh().position(vert) == at)
        .unwrap();
    session.pick(Ground::Model, Some(Element::Vert(corner)), false);
    let both = Transform {
        shift: Vec3::new(0.5, 0.0, 0.0),
        mirror: true,
        ..Transform::around(Vec3::ZERO)
    };
    session.run(Operation::Transform(both)).unwrap();
    let has = |session: &Session, at: Vec3| {
        let mut positions = session.mesh().positions().iter();
        positions.any(|held| held.distance(at) < 1e-4)
    };
    assert!(has(&session, Vec3::new(1.5, 1.0, 1.0)) && has(&session, Vec3::new(-1.5, 1.0, 1.0)));

    let soft = Transform {
        mirror: false,
        reach: Some(modeler_session::Reach {
            radius: 1.0,
            falloff: modeler_session::Falloff::Linear,
            connected: true,
        }),
        ..both
    };
    session.adjust(Operation::Transform(soft)).unwrap();
    let third = 1.0 / 3.0;
    assert!(has(&session, Vec3::new(1.0 + 0.5 * third, third, 1.0)));
    assert!(has(&session, Vec3::new(-1.0, 1.0, 1.0)));
}

#[test]
fn loops_are_picked_and_cut() {
    let mut session = session(SelectMode::EDGE);
    let sight = Sight::new(session.mesh(), front(), false);
    let (edge, share) = sight.edge(Vec2::new(200.0 + 100.0 / 3.0, 200.0)).unwrap();
    assert!((share - 0.5).abs() < 1e-3);
    session.pick_loop(Ground::Model, Element::Edge(edge), false, false);
    assert_eq!(picked(&session)[1], 12);
    session
        .run(Operation::LoopCut {
            edge,
            cuts: 2,
            slide: 0.0,
        })
        .unwrap();
    assert_eq!(session.mesh().face_count(), 54 + 24);
    assert_eq!(picked(&session)[1], 24);
}

#[test]
fn a_hole_is_made_and_closed_again() {
    let mut session = session(SelectMode::FACE);
    let face = front_face(&session);
    session.pick(Ground::Model, Some(face), false);
    session.run(Operation::Delete(Delete::Faces)).unwrap();
    assert_eq!(session.mesh().face_count(), 53);
    session.select(Ground::Model, |mesh| {
        mesh.set_select_mode(SelectMode::EDGE);
        mesh.select_boundary_loops(false, rikka_mesh_edit::WalkDelimit::empty());
        let rim: Vec<_> = mesh
            .edges()
            .filter(|&edge| mesh.is_edge_boundary(edge))
            .collect();
        for edge in rim {
            mesh.select_edge(edge, true);
        }
    });
    session
        .run(Operation::Fill(modeler_session::Filling::Grid))
        .unwrap();
    assert_eq!(session.mesh().face_count(), 54);

    session.select(Ground::Model, |mesh| mesh.select_all(SelectAction::Select));
    session.run(Operation::Subdivide).unwrap();
    assert_eq!(session.mesh().face_count(), 54 * 4);
    session.mesh().validate().unwrap();
    session.run(Operation::Merge(Merge::Distance(0.4))).unwrap();
    assert!(session.mesh().face_count() < 54 * 4);
    session.mesh().validate().unwrap();
}

#[test]
fn what_someone_else_changed_keeps_what_is_picked() {
    let mut document = document();
    let mut session = session(SelectMode::FACE);
    let face = front_face(&session);
    session.pick(Ground::Model, Some(face), false);
    let part = document.part_mut(&place()).unwrap();
    for position in part.mesh.positions.edit().iter_mut() {
        *position += Vec3::Y;
    }
    session.follow(&document).unwrap();
    let (at, _) = session.middle(Ground::Model).unwrap();
    assert!(at.distance(Vec3::new(0.0, 1.0, 1.0)) < 1e-4);
    assert_eq!(picked(&session)[2], 1);
    session.run(shift(Vec3::X)).unwrap();
    let part = document.part(&place()).unwrap();
    let kept = part.mesh.with_edits(&session.result()).unwrap();
    assert_eq!(kept.points, part.mesh.points);
}

fn follow(kind: Kind, from: Vec2, to: Vec2) -> Modal {
    let mut modal = Modal::new(kind, front(), (Vec3::Z, Vec3::Z), from);
    modal.move_to(to, Manner::default());
    modal
}

fn transform(modal: &Modal) -> Transform {
    match modal.operation() {
        Operation::Transform(transform) => transform,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_movement_follows_the_pointer_an_axis_or_a_number() {
    let middle = Vec2::splat(200.0);
    let mut modal = follow(Kind::Move, middle, Vec2::new(250.0, 180.0));
    assert!(transform(&modal).shift.distance(Vec3::new(0.5, 0.2, 0.0)) < 1e-4);
    modal.keep_to(Hold::Axis(0));
    assert!(transform(&modal).shift.distance(Vec3::new(0.5, 0.0, 0.0)) < 1e-4);
    modal.keep_to(Hold::Plane(0));
    modal.keep_to(Hold::Axis(1));
    for character in "2.5".chars() {
        assert!(modal.type_in(character));
    }
    assert!(!modal.type_in('g') && modal.type_in('-'));
    assert!(
        transform(&modal)
            .shift
            .distance(Vec3::new(0.0, -0.025, 0.0))
            < 1e-6
    );
    assert_eq!(modal.readout(), Readout::Length(-2.5));

    let slow = Manner {
        is_fine: true,
        snaps: false,
    };
    let mut fine = Modal::new(Kind::Move, front(), (Vec3::Z, Vec3::Z), middle);
    fine.move_to(Vec2::new(300.0, 200.0), slow);
    assert!((transform(&fine).shift.x - 0.1).abs() < 1e-4);
    let steps = Manner {
        is_fine: false,
        snaps: true,
    };
    fine.move_to(Vec2::new(300.7, 200.0), steps);
    assert!((transform(&fine).shift.x - 0.11).abs() < 1e-4);
}

#[test]
fn turning_and_scaling_go_around_the_middle() {
    let (right, above) = (Vec2::new(300.0, 200.0), Vec2::new(200.0, 100.0));
    let turned = transform(&follow(Kind::Turn, right, above)).turn * Vec3::X;
    assert!(turned.distance(Vec3::Y) < 1e-4, "{turned}");
    let mut scaled = follow(Kind::Scale, right, Vec2::new(400.0, 200.0));
    scaled.keep_to(Hold::Axis(1));
    assert!(transform(&scaled).scale.distance(Vec3::new(1.0, 2.0, 1.0)) < 1e-4);
}

#[test]
fn the_wheel_counts_cuts_and_segments() {
    let mut modal = follow(Kind::Bevel, Vec2::splat(200.0), Vec2::new(210.0, 200.0));
    modal.step(true);
    modal.step(true);
    modal.step(false);
    let Operation::Bevel {
        width, segments, ..
    } = modal.operation()
    else {
        panic!("a bevel");
    };
    assert!((width - 0.1).abs() < 1e-4 && segments == 2);
}

#[test]
fn new_points_get_the_ids_of_the_document() {
    let document = document();
    let before = document.part(&place()).unwrap().mesh.clone();
    let mut session = session(SelectMode::FACE);
    let face = front_face(&session);
    session.pick(Ground::Model, Some(face), false);
    let extrude = Operation::Extrude {
        height: 0.5,
        shift: Vec3::ZERO,
        individual: false,
    };
    session.run(extrude).unwrap();
    let after = before.with_edits(&session.result()).unwrap();
    assert!(session.settle(&before, &after));
    assert!(session.last().is_some());
    let again = after.with_edits(&session.result()).unwrap();
    assert_eq!(
        (again.points, again.faces),
        (after.points.clone(), after.faces.clone())
    );
    assert!(!session.settle(&before, &before));
}

#[test]
fn a_loop_cut_slides_once_it_is_let() {
    let edge = rikka_mesh_edit::EdgeId::new(0);
    let ends = [Vec3::new(-1.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 1.0)];
    let mut modal = follow(
        Kind::LoopCut(edge),
        Vec2::splat(200.0),
        Vec2::new(250.0, 200.0),
    );
    modal = modal.with_edge(ends);
    let slide = |modal: &Modal| match modal.operation() {
        Operation::LoopCut { slide, .. } => slide,
        other => panic!("{other:?}"),
    };
    assert_eq!(slide(&modal), 0.0);
    assert!(modal.let_slide() && !modal.let_slide());
    assert!((slide(&modal) - 0.5).abs() < 1e-4);
}

const FOUND: Operation = Operation::Lay(Lay::Unwrap {
    finds_seams: true,
    margin: 0.02,
});

fn unwrapped(mode: SelectMode) -> Session {
    let mut session = session(mode);
    session.lay_out(true, None);
    assert!(session.layout().is_none());
    session.select(Ground::Model, |mesh| mesh.select_all(SelectAction::Select));
    session.run(FOUND).unwrap();
    session
}

fn places(session: &Session) -> Vec<Vec3> {
    session.layout().unwrap().mesh().positions().to_vec()
}

#[test]
fn a_part_without_a_map_gets_one_that_lies_well() {
    let session = unwrapped(SelectMode::FACE);
    let places = places(&session);
    assert_eq!(places.len(), 6 * 16);
    let is_inside = |at: &Vec3| at.min_element() >= 0.0 && at.max_element() <= 1.0;
    assert!(places.iter().all(is_inside));
    let stretches = session.stretches();
    assert!(stretches.iter().all(|stretch| *stretch < 1.01));
    let maps = |session: &Session| {
        let mesh = Mesh::from_polymesh(&session.result(), Lineage([1; 16]));
        mesh.uv_maps.len()
    };
    assert_eq!(maps(&session), 1);

    let mut session = self::session(SelectMode::FACE);
    session.select(Ground::Model, |mesh| mesh.select_all(SelectAction::Select));
    session.run(FOUND).unwrap();
    assert_eq!(maps(&session), 1);
    assert!(session.layout().is_none());
}

#[test]
fn an_island_moves_alone_and_shows_on_the_model() {
    let mut session = unwrapped(SelectMode::FACE);
    let before = places(&session);
    let face = session
        .seen(Ground::Layout)
        .unwrap()
        .faces()
        .next()
        .unwrap();
    session.pick(Ground::Layout, Some(Element::Face(face)), false);
    session.select(Ground::Layout, |mesh| {
        mesh.select_linked(Default::default())
    });
    assert_eq!(picked(&session)[2], 9);
    let shift = |by: Vec3| {
        Operation::Lay(Lay::Transform(Transform {
            shift: by,
            ..Transform::around(Vec3::ZERO)
        }))
    };
    session.run(shift(Vec3::X)).unwrap();
    session.adjust(shift(Vec3::new(0.25, 0.0, 0.0))).unwrap();
    let after = places(&session);
    let moved = before
        .iter()
        .zip(&after)
        .filter(|(one, other)| one != other);
    let moved: Vec<Vec3> = moved.map(|(one, other)| *other - *one).collect();
    assert_eq!(moved.len(), 16);
    assert!(moved.iter().all(|by| by.distance(Vec3::X * 0.25) < 1e-6));
    session.cancel();
    assert_eq!(places(&session), before);
}

#[test]
fn pins_hold_while_faces_are_laid_out_again() {
    let mut session = unwrapped(SelectMode::VERT);
    let corner = session
        .seen(Ground::Layout)
        .unwrap()
        .verts()
        .next()
        .unwrap();
    session.pick(Ground::Layout, Some(Element::Vert(corner)), false);
    let aside = Transform {
        shift: Vec3::new(2.0, 1.0, 0.0),
        ..Transform::around(Vec3::ZERO)
    };
    session.run(Operation::Lay(Lay::Transform(aside))).unwrap();
    let held = places(&session)[corner.index()];
    session.run(Operation::Lay(Lay::Pin(true))).unwrap();
    session.select(Ground::Model, |mesh| mesh.select_all(SelectAction::Select));
    session
        .run(Operation::Lay(Lay::Unwrap {
            finds_seams: false,
            margin: 0.02,
        }))
        .unwrap();
    let layout = session.layout().unwrap();
    assert_eq!(layout.pinned().iter().filter(|pinned| **pinned).count(), 1);
    assert!(places(&session).iter().any(|at| at.distance(held) < 1e-5));
    assert!(session.stretches().iter().all(|stretch| *stretch < 1.01));
}

#[test]
fn islands_are_joined_and_parted() {
    let mut session = unwrapped(SelectMode::EDGE);
    let shared: Vec<_> = {
        let mesh = session.mesh();
        let is_top_front = |vert| {
            let at = mesh.position(vert);
            (at.y - 1.0).abs() < 1e-4 && (at.z - 1.0).abs() < 1e-4
        };
        let edges = mesh.edges();
        edges
            .filter(|&edge| mesh.edge_verts(edge).into_iter().all(is_top_front))
            .collect()
    };
    assert_eq!(shared.len(), 3);
    session.select(Ground::Model, |mesh| {
        mesh.select_all(SelectAction::Deselect);
        for edge in shared {
            mesh.select_edge(edge, true);
        }
    });
    session.run(Operation::Lay(Lay::Stitch)).unwrap();
    assert_eq!(places(&session).len(), 6 * 16 - 4);
    assert!(session.stretches().iter().all(|stretch| *stretch < 1.01));

    session.select(Ground::Layout, |mesh| {
        mesh.set_select_mode(SelectMode::FACE);
        mesh.select_all(SelectAction::Deselect);
    });
    let inner = {
        let flat = session.seen(Ground::Layout).unwrap();
        let is_inner = |&face: &_| {
            flat.face_edges(face)
                .all(|edge| flat.edge_face_count(edge) == 2)
        };
        flat.faces().find(is_inner).unwrap()
    };
    session.pick(Ground::Layout, Some(Element::Face(inner)), false);
    session.run(Operation::Lay(Lay::TearOff)).unwrap();
    assert_eq!(places(&session).len(), 6 * 16 - 4 + 4);
    assert_eq!(picked(&session)[2], 1);

    session.run(Operation::Lay(Lay::Align(Along::U))).unwrap();
    let flat = session.seen(Ground::Layout).unwrap();
    let heights: Vec<f32> = flat
        .face_verts(inner)
        .map(|vert| flat.position(vert).y)
        .collect();
    assert!(
        heights
            .iter()
            .all(|height| (height - heights[0]).abs() < 1e-6)
    );
}
