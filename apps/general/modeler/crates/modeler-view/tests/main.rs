use std::sync::Arc;

use glam::{Quat, Vec2, Vec3};
use modeler_edit::{Side, SightFrom, Step, Supplies, apply, bake};
use modeler_project::Reference;
use modeler_view::{
    Backdrop, Bench, Board, Mode, Picture, Shot, Stage, Staged, Studio, Subject, Workpiece,
    compare, layout, rule,
};
use rikka_mesh_edit::{EditMesh, SelectMode};
use rikka_model_core::Bounds;
use rikka_polymesh::Polymesh;
use rikka_renderer_3d::{Background, Frame, OffscreenViewport, Three, ToneMapping, ViewportConfig};
use rikka_rk3d::{Document, ModelId, ModelInfo, ModelKind, TextureSlot};
use rikka_types::PixelSize;
use serde_json::{Value, json};

const SIZE: PixelSize = PixelSize {
    width: 128,
    height: 128,
};

fn made(steps: Value) -> Document {
    let document = Document::new(ModelInfo::new(
        ModelId([1; 16]),
        ModelKind::Character,
        "Test",
    ));
    let steps: Vec<Step> = steps
        .as_array()
        .unwrap()
        .iter()
        .map(|step| {
            let mut fields = step.as_object().unwrap().clone();
            let op = fields.remove("op").unwrap();
            Step::read(op.as_str().unwrap(), fields).unwrap()
        })
        .collect();
    apply(&document, &steps, &Supplies::default())
        .unwrap_or_else(|refusal| panic!("{refusal:?}"))
        .document
}

fn board() -> Document {
    made(json!([
        { "op": "rig.bone", "bone": "hips", "at": [0, 0, 0], "tail": [0, 1, 0], "human": "hips" },
        { "op": "shape.box", "part": "body/board", "at": [0, 0, 0], "size": [1, 1, 0.1],
          "material": "paint", "bind": "hips" },
        { "op": "uv.unwrap", "part": "body/board", "angle": 40 },
        { "op": "material.set", "material": "paint", "outline": 0, "shade": "#ffffff" },
        { "op": "paint.layer", "material": "paint", "layer": "ground",
          "content": { "kind": "gradient", "from": [-0.5, 0, 0], "to": [0.5, 0, 0],
                       "colors": [[0.49, "#ff0000"], [0.51, "#0000ff"]] } },
    ]))
}

fn at(picture: &Picture, x: u32, y: u32) -> [u8; 3] {
    let start = ((y * picture.size.width + x) * 4) as usize;
    [
        picture.rgba[start],
        picture.rgba[start + 1],
        picture.rgba[start + 2],
    ]
}

#[test]
fn a_painted_board_looks_as_painted_from_the_front_and_mirrored_from_the_back() {
    let renderer = rikka_test_renderer::fluid_renderer("modeler-view").unwrap();
    let (_lock, renderer) = renderer.split();
    let mut studio = Studio::with_renderer(renderer).unwrap();
    let mut document = board();
    assert_eq!(bake(&mut document, studio.compute()).unwrap().len(), 1);
    assert!(bake(&mut document, studio.compute()).unwrap().is_empty());
    let subject = Subject::new(Arc::new(document));
    let shot = |staged: &Staged, side: Side| {
        Shot::around(staged.bounds(), SightFrom::from(side).turn(), SIZE)
    };
    let staged = Staged::new(&subject).unwrap();
    let shots = [shot(&staged, Side::Front), shot(&staged, Side::Back)];
    let pictures = studio.shoot(staged, &shots).unwrap();
    let is_red = |[r, _, b]: [u8; 3]| r > b.saturating_add(40);
    let is_blue = |[r, _, b]: [u8; 3]| b > r.saturating_add(40);
    let (front, back) = (&pictures[0], &pictures[1]);
    assert!(
        is_red(at(front, 40, 64)) && is_blue(at(front, 90, 64)),
        "{:?} {:?}",
        at(front, 40, 64),
        at(front, 90, 64)
    );
    assert!(is_blue(at(back, 40, 64)) && is_red(at(back, 90, 64)));

    for mode in [
        Mode::Clay,
        Mode::Wire,
        Mode::Parts,
        Mode::Checker,
        Mode::Facing,
        Mode::Weights("body#hips".parse().unwrap()),
    ] {
        let subject = Subject {
            mode: mode.clone(),
            ..subject.clone()
        };
        let staged = Staged::new(&subject).unwrap();
        let shots = [shot(&staged, Side::Front)];
        let picture = studio.shoot(staged, &shots).unwrap().remove(0);
        let (middle, corner) = (at(&picture, 60, 60), at(&picture, 2, 2));
        assert_ne!(middle, corner, "{mode:?} shows nothing");
        if mode == Mode::Facing {
            assert!(is_blue(middle), "the outside is blue, not {middle:?}");
        }
    }

    let flat = layout(
        &subject.document,
        &"body#paint".parse().unwrap(),
        TextureSlot::BaseColor,
        256,
    );
    let flat = flat.unwrap();
    let colors = flat
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] > 200 && pixel[2] < 60)
        .count();
    assert!(colors > 500, "{colors}");
}

#[test]
fn a_uv_map_is_drawn_with_its_origin_at_the_lower_left() {
    let mut document = board();
    let board = "body/board".parse().unwrap();
    let mesh = &mut document.part_mut(&board).unwrap().mesh;
    for uv in mesh.uv_maps[0].values.edit().iter_mut() {
        uv.y *= 0.4;
    }
    let material = "body#paint".parse().unwrap();
    let flat = layout(&document, &material, TextureSlot::Matcap, 256).unwrap();
    let drawn = |rows: std::ops::Range<u32>| {
        rows.flat_map(|y| (0..256).map(move |x| (x, y)))
            .filter(|&(x, y)| at(&flat, x, y)[1] > 100)
            .count()
    };
    assert_eq!(drawn(0..150), 0);
    assert!(drawn(150..256) > 200);
}

#[test]
fn places_and_pixels_map_onto_each_other() {
    let turn = SightFrom {
        yaw: 35.0,
        pitch: 12.0,
    }
    .turn();
    let shot = Shot::around(
        Bounds::from_points([Vec3::new(-0.5, 0.0, -0.2), Vec3::new(0.5, 1.6, 0.2)]),
        turn,
        SIZE,
    );
    let at = shot.place(glam::Vec2::new(30.0, 90.0));
    assert!(shot.pixel(at).distance(glam::Vec2::new(30.0, 90.0)) < 1e-3);
    let left = SightFrom::from(Side::Left).turn();
    assert!(
        (left * Vec3::Z).distance(Vec3::X) < 1e-6,
        "the left is looked at from +x"
    );
    let top = SightFrom::from(Side::Top).turn();
    assert!((top * Vec3::Z).distance(Vec3::Y) < 1e-6);
}

#[test]
fn an_outline_is_measured_against_a_reference() {
    let mut pixels = vec![0u8; 100 * 100 * 4];
    for y in 0..100 {
        for x in 25..75 {
            pixels[(y * 100 + x) * 4..][..4].copy_from_slice(&[90, 90, 90, 255]);
        }
    }
    let image = rikka_image::Image::from_rgba8(100, 100, pixels).unwrap();
    let bytes: Arc<[u8]> = image.encode(rikka_image::Png).unwrap().into();
    let staged = Staged::new(&Subject {
        mode: Mode::Clay,
        ..Subject::new(Arc::new(board()))
    })
    .unwrap();
    let reference = Reference::new("Sheet", bytes, Quat::IDENTITY, None, staged.bounds()).unwrap();
    let shot = Shot::around(staged.bounds(), Quat::IDENTITY, SIZE);
    let mut picture = Picture {
        size: SIZE,
        rgba: vec![128; (SIZE.width * SIZE.height * 4) as usize],
    };
    let found = compare(&mut picture, &shot, staged.surfaces(), &reference, &image);
    assert!((found.overlap - 0.5).abs() < 0.03, "{}", found.overlap);
    let span = found.spans[7];
    let (model, wanted) = (span.model.unwrap(), span.reference.unwrap());
    assert!(
        (model[0] + 0.5).abs() < 0.01 && (wanted[1] - 0.25).abs() < 0.01,
        "{span:?}"
    );
    let step = rule(&mut picture, &shot, None).unwrap();
    assert!((step - 0.5).abs() < 1e-6 || step < 0.5);
}

#[test]
fn a_workpiece_shows_what_is_picked_in_place_of_its_part() {
    let document = Arc::new(board());
    let place: rikka_rk3d::PartRef = "body/board".parse().unwrap();
    let mut subject = Subject::new(Arc::clone(&document));
    subject.without.insert(place.clone());
    let whole = document.part(&place).unwrap().mesh.to_polymesh();
    let mut mesh = EditMesh::from_polymesh(&whole).unwrap();
    mesh.set_select_mode(SelectMode::FACE);
    mesh.update_normals();

    let renderer = rikka_test_renderer::renderer_3d("modeler-workpiece").unwrap();
    let (_lock, mut renderer) = renderer.split();
    let staged = Staged::new(&subject).unwrap();
    let stage = Stage::upload(&mut renderer, staged).unwrap();
    let mut bench = Bench::new(&mut renderer).unwrap();
    let config = ViewportConfig::new(SIZE.width, SIZE.height).identity(false);
    let mut viewport = OffscreenViewport::open(&mut renderer, config).unwrap();
    let around = Bounds {
        min: Vec3::splat(-0.5),
        max: Vec3::splat(0.5),
    };
    let shot = Shot::around(around, Quat::IDENTITY, SIZE);
    let mut color = |piece: Option<Workpiece>| {
        let mut frame = stage.frame(shot.camera());
        frame.background(Background::Color(Vec3::ZERO));
        if let Some(piece) = piece {
            bench.lay(&mut renderer, piece).unwrap();
            bench.draw(&mut frame);
        }
        renderer
            .three()
            .render(viewport.viewport_mut(), &frame)
            .unwrap();
        let rgba = viewport.read_pixels(&mut renderer).unwrap();
        let picture = Picture { size: SIZE, rgba };
        at(&picture, SIZE.width / 2 + 9, SIZE.height / 2 + 5)
    };
    assert_eq!(color(None), [0, 0, 0]);
    let [red, _, blue] = color(Some(Workpiece::new(&mesh, false, None)));
    assert!(red > 170 && blue >= red, "{red} {blue}");
    let front: Vec<_> = mesh
        .faces()
        .filter(|&face| mesh.face_normal(face).z > 0.9)
        .collect();
    for face in front {
        mesh.select_face(face, true);
    }
    let [red, _, blue] = color(Some(Workpiece::new(&mesh, false, None)));
    assert!(red > blue + 40, "{red} {blue}");
}

#[test]
fn a_uv_map_lies_over_its_image_with_what_is_picked() {
    let document = {
        let renderer = rikka_test_renderer::fluid_renderer("modeler-board").unwrap();
        let (_lock, renderer) = renderer.split();
        let mut document = board();
        bake(
            &mut document,
            Studio::with_renderer(renderer).unwrap().compute(),
        )
        .unwrap();
        document
    };
    let material = "body#paint".parse().unwrap();
    let slot = TextureSlot::BaseColor;
    assert!(Backdrop::digest(&document, &material, slot).is_some());
    assert!(Backdrop::digest(&document, &material, TextureSlot::Matcap).is_none());
    let image = Backdrop::image(&document, &material, slot)
        .unwrap()
        .unwrap();
    let seen = layout(&document, &material, slot, SIZE.width).unwrap();

    let renderer = rikka_test_renderer::renderer_3d("modeler-board").unwrap();
    let (_lock, mut renderer) = renderer.split();
    let mut board = Board::new(&mut renderer);
    board.hang(&mut renderer, Some(&image)).unwrap();
    let mut bench = Bench::new(&mut renderer).unwrap();
    let config = ViewportConfig::new(SIZE.width, SIZE.height).identity(false);
    let mut viewport = OffscreenViewport::open(&mut renderer, config).unwrap();
    let around = Bounds {
        min: Vec3::ZERO,
        max: Vec3::new(1.0, 1.0, 0.0),
    };
    let shot = Shot::around(around, Quat::IDENTITY, SIZE);
    let mut drawn = |piece: Workpiece| {
        let mut frame = Frame::new(shot.camera());
        frame.background(Background::Color(Vec3::ZERO));
        frame.tone_mapping(ToneMapping::Clamp);
        board.draw(&mut frame);
        bench.lay(&mut renderer, piece).unwrap();
        bench.draw(&mut frame);
        renderer
            .three()
            .render(viewport.viewport_mut(), &frame)
            .unwrap();
        let rgba = viewport.read_pixels(&mut renderer).unwrap();
        Picture { size: SIZE, rgba }
    };
    let pixel = |u: f32, v: f32| {
        let at = shot.pixel(Vec3::new(u, v, 0.0));
        (at.x as u32, at.y as u32)
    };
    let plain = drawn(Workpiece::default());
    let mut alike = 0;
    for (u, v) in (0..64).map(|at| ((at % 8) as f32, (at / 8) as f32)) {
        let (u, v) = ((u + 0.4) / 8.0, (v + 0.4) / 8.0);
        let (x, y) = pixel(u, v);
        let wanted = at(
            &seen,
            (u * SIZE.width as f32) as u32,
            ((1.0 - v) * SIZE.height as f32) as u32,
        );
        let is_near = |(one, other): (u8, u8)| one.abs_diff(other) < 40;
        let got = at(&plain, x, y);
        alike += usize::from(got.into_iter().zip(wanted).all(is_near));
    }
    assert!(alike > 48, "{alike} of 64 places look like the image");

    let corners = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
    let positions = corners.map(|at| (at * 0.5 + Vec2::splat(0.25)).extend(0.0));
    let sheet = Polymesh::from_polygons(positions.to_vec(), [[0u32, 1, 2, 3]]);
    let mut flat = EditMesh::from_polymesh(&sheet).unwrap();
    board.hang(&mut renderer, None).unwrap();
    let mut middle = |flat: &EditMesh, stretches: Option<&[f32]>| {
        let mut frame = Frame::new(shot.camera());
        frame.background(Background::Color(Vec3::ZERO));
        frame.tone_mapping(ToneMapping::Clamp);
        bench
            .lay(&mut renderer, Workpiece::flat(flat, &[true; 4], stretches))
            .unwrap();
        bench.draw(&mut frame);
        renderer
            .three()
            .render(viewport.viewport_mut(), &frame)
            .unwrap();
        let rgba = viewport.read_pixels(&mut renderer).unwrap();
        let (x, y) = pixel(0.45, 0.4);
        at(&Picture { size: SIZE, rgba }, x, y)
    };
    let [red, _, blue] = middle(&flat, Some(&[1.0]));
    assert!(blue > red + 60, "{red} {blue}");
    let [red, _, blue] = middle(&flat, Some(&[3.0]));
    assert!(red > blue + 60, "{red} {blue}");
    let face = flat.faces().next().unwrap();
    flat.set_select_mode(SelectMode::FACE);
    flat.select_face(face, true);
    let [red, _, blue] = middle(&flat, None);
    assert!(red > blue + 40, "{red} {blue}");
}
