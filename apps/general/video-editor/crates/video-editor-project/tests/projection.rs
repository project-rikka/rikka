use crate::support::{clip, inserted, near, near_point, square};
use rikka_figure::Affine;
use rikka_types::{Point, Rect};
use video_editor_project::{Homography, Placement, Project, Viewpoint};

#[test]
fn homography_compose_invert_and_matrix() {
    let affine = Affine::rotation(30.0).then(Affine::translation(5.0, -7.0));
    let map = Homography::from_affine(affine);
    let rows = map.matrix();

    assert_eq!(rows[2], [0.0, 0.0, 1.0]);
    assert!(near(rows[0][2], 5.0, 1e-6) && near(rows[1][2], -7.0, 1e-6));
    let point = Point::new(3.0, 4.0);
    assert!(near_point(
        map.apply(point).expect("a point"),
        affine.apply(point),
        1e-5
    ));
    let back = map.inverse().expect("an inverse");
    assert!(near_point(
        map.then(back).apply(point).expect("a point"),
        point,
        1e-5
    ));
    assert_eq!(map.affine().map(|affine| affine.tx), Some(5.0));
    let scaled = Homography::about(Point::new(10.0, 10.0), 0.5);
    assert_eq!(
        scaled.apply(Point::new(20.0, 10.0)),
        Some(Point::new(15.0, 10.0))
    );
}

fn corners(side: f32) -> [Point; 4] {
    let half = side / 2.0;
    [
        Point::new(-half, -half),
        Point::new(half, -half),
        Point::new(half, half),
        Point::new(-half, half),
    ]
}

fn frame() -> Rect {
    Rect::new(0.0, 0.0, 1920.0, 1080.0)
}

fn shot_of(placement: Placement) -> video_editor_project::Shot {
    let (project, id) = inserted(
        &Project::new(),
        square(1000.0).with_placement(placement),
        0,
        30,
    );
    project
        .shot(clip(&project, id), 0, Viewpoint::Output)
        .expect("a shot")
}

#[test]
fn clipping_keeps_visible_polygon() {
    let flat = shot_of(Placement::default());
    assert!(!flat.projection.crosses_near_plane(&corners(400.0)));
    assert_eq!(flat.projection.clipped(&corners(400.0), frame()).len(), 4);
    let wide = flat.projection.clipped(&corners(4000.0), frame());
    for local in &wide {
        let projected = flat.projection.map(*local).expect("in front");
        assert!(frame().inflate(0.01).contains(projected), "{projected:?}");
    }

    let shots = shot_of(Placement {
        x: 200.0,
        depth: -2300.0,
        tilt_y: 75.0,
        three_d: true,
        ..Placement::default()
    });
    assert!(shots.projection.crosses_near_plane(&corners(1000.0)));
    let clipped = shots.projection.clipped(&corners(1000.0), frame());
    assert!(clipped.len() >= 3);
    for local in &clipped {
        let projected = shots.projection.map(*local).expect("in front");
        assert!(frame().inflate(0.01).contains(projected), "{projected:?}");
    }
}
