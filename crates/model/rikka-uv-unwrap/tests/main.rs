use glam::{Vec2, Vec3};
use rikka_mesh_build::{Cap, Ring, loft, revolve};
use rikka_polymesh::Polymesh;
use rikka_uv_unwrap::{
    Chart, Packing, Pins, Quality, Unflattenable, charts, density, even_out, flatten, pack, relax,
    stitch, straighten, unfold,
};

const PACKING: Packing = Packing {
    margin: 0.01,
    turns: true,
};

fn unwrapped(mesh: &Polymesh, cuts: &[bool], count: usize) -> (Vec<Vec2>, Quality) {
    let faces: Vec<u32> = (0..mesh.face_count() as u32).collect();
    let charts = charts(mesh, &faces, cuts);
    assert_eq!(charts.len(), count);
    let mut flat: Vec<Vec<Vec2>> = charts
        .iter()
        .map(|chart| flatten(mesh, chart, None).expect("it lies flat"))
        .collect();
    pack(&mut flat, PACKING);
    let mut uvs = vec![Vec2::ZERO; mesh.corner_count()];
    for (chart, points) in charts.iter().zip(&flat) {
        for (corners, point) in chart.places.iter().zip(points) {
            for &corner in corners {
                uvs[corner as usize] = *point;
            }
        }
    }
    let quality = Quality::of(mesh, &faces, &uvs);
    (uvs, quality)
}

fn cut_where(mesh: &Polymesh, is_cut: impl Fn(Vec3, Vec3) -> bool) -> Vec<bool> {
    mesh.edges
        .iter()
        .map(|edge| {
            let [a, b] = edge.map(|point| mesh.positions[point as usize]);
            is_cut(a, b)
        })
        .collect()
}

fn cylinder() -> Polymesh {
    let ring = |height: f32| -> Vec<Vec3> {
        let outline = Ring {
            width: 1.0,
            depth: 1.0,
            roundness: 2.0,
        };
        (0..24)
            .map(|at| {
                let point = outline.point(at as f32 / 24.0);
                Vec3::new(point.x, height, -point.y)
            })
            .collect()
    };
    let rows: Vec<Vec<Vec3>> = (0..6).map(|row| ring(row as f32 * 0.4)).collect();
    loft(&rows, None, true, Cap::Open, Cap::Open)
        .and_then(|sheet| sheet.build("uv"))
        .expect("a cylinder")
}

#[test]
fn a_cut_cylinder_becomes_a_rectangle_without_stretch() {
    let mesh = cylinder();
    let is_seam = |a: Vec3, b: Vec3| (a.x - 0.5).abs() < 1e-5 && (b.x - 0.5).abs() < 1e-5;
    let (uvs, quality) = unwrapped(&mesh, &cut_where(&mesh, is_seam), 1);
    assert!(quality.stretch < 1.01, "stretch {}", quality.stretch);
    assert!(quality.turned_over.is_empty() && quality.collapsed.is_empty());
    assert!(
        uvs.iter()
            .all(|uv| uv.min_element() >= 0.0 && uv.max_element() <= 1.0)
    );
}

#[test]
fn more_charts_than_the_margin_leaves_room_for_still_fit() {
    let square = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y].map(|corner| corner * 30.0);
    let mut charts = vec![square.to_vec(); 400];
    let packing = Packing {
        margin: 0.1,
        ..PACKING
    };
    let scale = pack(&mut charts, packing);
    assert!(scale > 0.0 && scale * 30.0 < 0.05, "{scale}");
    assert!(
        charts
            .iter()
            .flatten()
            .all(|at| at.min_element() >= 0.0 && at.max_element() <= 1.0)
    );
}

#[test]
fn a_halved_ball_makes_two_charts_that_stay_apart() {
    let outline: Vec<Vec2> = (0..=12)
        .map(|at| {
            let angle = std::f32::consts::PI * at as f32 / 12.0;
            Vec2::new(if at % 12 == 0 { 0.0 } else { angle.sin() }, -angle.cos())
        })
        .collect();
    let mesh = revolve(&outline, Vec3::ZERO, 24, false)
        .build("uv")
        .expect("a ball");
    let faces: Vec<u32> = (0..mesh.face_count() as u32).collect();
    let whole = charts(&mesh, &faces, &vec![false; mesh.edge_count()]);
    assert_eq!(flatten(&mesh, &whole[0], None), Err(Unflattenable::Closed));

    let cuts = cut_where(&mesh, |a, b| a.y.abs() < 1e-5 && b.y.abs() < 1e-5);
    let (uvs, quality) = unwrapped(&mesh, &cuts, 2);
    assert!(quality.turned_over.is_empty());
    assert!(quality.stretch < 1.6, "stretch {}", quality.stretch);
    let bounds = |upper: bool| {
        let owners = mesh.corner_faces();
        let (mut low, mut high) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
        for (corner, uv) in uvs.iter().enumerate() {
            let face = owners[corner] as usize;
            let middle: f32 = mesh
                .face_verts(face)
                .iter()
                .map(|&point| mesh.positions[point as usize].y)
                .sum();
            if (middle > 0.0) == upper {
                low = low.min(*uv);
                high = high.max(*uv);
            }
        }
        (low, high)
    };
    let ((a_low, a_high), (b_low, b_high)) = (bounds(true), bounds(false));
    let apart = (a_low - b_high).max(b_low - a_high).max_element();
    assert!(
        apart >= PACKING.margin * 0.9,
        "the charts are {apart} apart"
    );
}

fn is_seam(a: Vec3, b: Vec3) -> bool {
    (a.x - 0.5).abs() < 1e-5 && (b.x - 0.5).abs() < 1e-5
}

fn worst(mesh: &Polymesh, uvs: &[Vec2]) -> f32 {
    let stretches = rikka_uv_unwrap::stretches(mesh, uvs);
    stretches.into_iter().fold(1.0, f32::max)
}

fn whole_chart(mesh: &Polymesh) -> Chart {
    let faces: Vec<u32> = (0..mesh.face_count() as u32).collect();
    let charts = charts(mesh, &faces, &cut_where(mesh, is_seam));
    charts.into_iter().next().expect("a chart")
}

#[test]
fn pinned_corners_keep_their_place_and_give_the_size() {
    let mesh = cylinder();
    let chart = whole_chart(&mesh);
    let mut uvs = vec![Vec2::ZERO; mesh.corner_count()];
    chart.write(&flatten(&mesh, &chart, None).unwrap(), &mut uvs);
    let mut held = vec![false; mesh.corner_count()];
    let ends = [0, chart.places.len() - 1];
    let turned = |at: Vec2| Vec2::new(0.6 - at.y * 0.1, 0.2 + at.x * 0.1);
    let wanted = ends.map(|place| turned(uvs[chart.places[place][0] as usize]));
    for (place, at) in ends.into_iter().zip(wanted) {
        for &corner in &chart.places[place] {
            held[corner as usize] = true;
            uvs[corner as usize] = at;
        }
    }
    let pins = Pins {
        held: &held,
        uvs: &uvs,
    };
    let laid = flatten(&mesh, &chart, Some(pins)).unwrap();
    for (place, at) in ends.into_iter().zip(wanted) {
        assert!(laid[place].distance(at) < 1e-5);
    }
    chart.write(&laid, &mut uvs);
    assert!(worst(&mesh, &uvs) < 1.05, "{}", worst(&mesh, &uvs));
    let density = density(&mesh, &chart.faces, &uvs).unwrap();
    assert!((density - 0.1).abs() < 2e-3, "{density}");
}

#[test]
fn a_crumpled_map_relaxes_around_what_is_held() {
    let mesh = cylinder();
    let chart = whole_chart(&mesh);
    let mut places = flatten(&mesh, &chart, None).unwrap();
    let held: Vec<bool> = {
        let mut held = vec![false; mesh.corner_count()];
        chart.places[0]
            .iter()
            .for_each(|&corner| held[corner as usize] = true);
        held
    };
    let stays = places[0];
    for (place, at) in places.iter_mut().enumerate().skip(1) {
        *at += Vec2::new((place % 3) as f32, (place % 5) as f32) * 0.008;
    }
    let mut uvs = vec![Vec2::ZERO; mesh.corner_count()];
    chart.write(&places, &mut uvs);
    let before = worst(&mesh, &uvs);
    let pins = Pins {
        held: &held,
        uvs: &uvs,
    };
    let relaxed = relax(&mesh, &chart, pins, 20).unwrap();
    assert!(relaxed[0].distance(stays) < 1e-6);
    chart.write(&relaxed, &mut uvs);
    let after = worst(&mesh, &uvs);
    assert!(before > 1.2 && after < 1.05, "{before} became {after}");
}

#[test]
fn stitched_charts_meet_and_even_out() {
    let mesh = cylinder();
    let is_ring = |a: Vec3, b: Vec3| (a.y - 0.8).abs() < 1e-5 && (b.y - 0.8).abs() < 1e-5;
    let cuts = cut_where(&mesh, |a, b| is_seam(a, b) || is_ring(a, b));
    let faces: Vec<u32> = (0..mesh.face_count() as u32).collect();
    let charts = charts(&mesh, &faces, &cuts);
    assert_eq!(charts.len(), 2);
    let mut uvs = vec![Vec2::ZERO; mesh.corner_count()];
    for (chart, scale) in charts.iter().zip([0.1, 0.3]) {
        let places = flatten(&mesh, chart, None).unwrap();
        let turn = Vec2::from_angle(scale * 7.0) * scale;
        let places: Vec<Vec2> = places.iter().map(|at| turn.rotate(*at)).collect();
        chart.write(&places, &mut uvs);
    }
    let density = |chart: &Chart, uvs: &[Vec2]| density(&mesh, &chart.faces, uvs).unwrap();
    let mut evened = uvs.clone();
    even_out(&mesh, &charts.iter().collect::<Vec<_>>(), &mut evened);
    let [one, other] = [0, 1].map(|chart| density(&charts[chart], &evened));
    assert!((one / other - 1.0).abs() < 1e-3, "{one} and {other}");

    let joints: Vec<u32> = (0..mesh.edge_count())
        .filter(|&edge| {
            let [a, b] = mesh.edges[edge].map(|point| mesh.positions[point as usize]);
            is_ring(a, b)
        })
        .map(|edge| edge as u32)
        .collect();
    stitch(&mesh, &charts, &joints, &mut uvs);
    assert!(worst(&mesh, &uvs) < 1.05, "{}", worst(&mesh, &uvs));
    let quality = Quality::of(&mesh, &faces, &uvs);
    assert!(quality.turned_over.is_empty());
    let [one, other] = [0, 1].map(|chart| density(&charts[chart], &uvs));
    assert!((one / other - 1.0).abs() < 0.02, "{one} and {other}");
}

#[test]
fn quads_become_straight_rows() {
    let mesh = cylinder();
    let chart = whole_chart(&mesh);
    let mut places = flatten(&mesh, &chart, None).unwrap();
    for at in &mut places {
        *at = Vec2::new(at.x + (at.y * 2.0).sin() * 0.3, at.y + at.x * 0.2) * 0.1;
    }
    let mut uvs = vec![Vec2::ZERO; mesh.corner_count()];
    chart.write(&places, &mut uvs);
    straighten(&mesh, &chart, &vec![true; mesh.face_count()], &mut uvs).unwrap();
    assert!(worst(&mesh, &uvs) < 1.05, "{}", worst(&mesh, &uvs));
    for face in 0..mesh.face_count() {
        let corners: Vec<Vec2> = mesh.face(face).map(|corner| uvs[corner]).collect();
        for at in 0..4 {
            let side = corners[(at + 1) % 4] - corners[at];
            assert!(side.abs().min_element() < 1e-5, "{side}");
        }
    }
}

#[test]
fn seams_are_found_where_none_are_marked() {
    let mesh = cylinder();
    let faces: Vec<u32> = (0..mesh.face_count() as u32).collect();
    let mut cuts = vec![false; mesh.edge_count()];
    let laid = unfold(&mesh, &faces, &mut cuts, true, None);
    assert_eq!(laid.len(), 1);
    assert!(cuts.contains(&true));
    let quality = Quality::of_chart(&mesh, &laid[0].0, &laid[0].1);
    assert!(quality.stretch < 1.01, "stretch {}", quality.stretch);
}
