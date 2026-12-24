use glam::{Vec2, Vec3};
use modeler_edit::{Step, Supplies, apply, bake, layers};
use modeler_paint::{Brush, Easel, Mode, Pressure, Spot, Surface, Trail, surface};
use rikka_rk3d::{Document, ElementRef, Key, ModelId, ModelInfo, ModelKind, TextureSlot};
use rikka_spatial::Ray;
use serde_json::{Value, json};

const SLOT: TextureSlot = TextureSlot::BaseColor;
const RED: Vec3 = Vec3::X;

fn made(document: &Document, steps: Value) -> Document {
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
    apply(document, &steps, &Supplies::default())
        .unwrap_or_else(|refusal| panic!("{refusal:?}"))
        .document
}

/// A white box with a sheet to draw on, whose sides lie apart in the UV map.
fn document() -> Document {
    let empty = Document::new(ModelInfo::new(ModelId([1; 16]), ModelKind::Prop, "Box"));
    made(
        &empty,
        json!([
            { "op": "shape.box", "part": "body/box", "at": [0, 0, 0], "size": [1, 1, 1],
              "material": "wood" },
            { "op": "uv.unwrap", "part": "body/box", "angle": 40 },
            { "op": "paint.layer", "material": "wood", "layer": "hand", "name": "手描き",
              "content": { "kind": "drawing" } },
            { "op": "paint.set", "material": "wood", "size": 256 },
        ]),
    )
}

fn wood() -> ElementRef {
    "body#wood".parse().unwrap()
}

fn brush() -> Brush {
    Brush {
        color: RED,
        radius: 0.1,
        hardness: 0.9,
        pressure: Pressure::default(),
        ..Brush::default()
    }
}

fn front(surface: &Surface, x: f32, y: f32) -> Spot {
    let ray = Ray::new(Vec3::new(x, y, 5.0), Vec3::NEG_Z).unwrap();
    surface.hit(&ray).unwrap()
}

fn side(surface: &Surface, z: f32, y: f32) -> Spot {
    let ray = Ray::new(Vec3::new(5.0, y, z), Vec3::NEG_X).unwrap();
    surface.hit(&ray).unwrap()
}

fn with_easel(document: &mut Document, work: impl FnOnce(&mut Easel, &Document)) {
    let renderer = rikka_test_renderer::compute_renderer("modeler-paint").unwrap();
    let compute = renderer.gpu().compute().unwrap();
    bake(document, &compute).unwrap();
    let hand = Key::new("hand").unwrap();
    let mut easel = Easel::new(&compute, document, &wood(), &hand, SLOT).unwrap();
    work(&mut easel, document);
}

fn is_near(color: Option<Vec3>, wanted: Vec3) -> bool {
    color.is_some_and(|color| color.distance(wanted) < 0.03)
}

#[test]
fn a_stroke_runs_over_the_edge_and_finishes_the_images() {
    let mut document = document();
    let surface = surface(&document, &wood(), None).unwrap();
    with_easel(&mut document, |easel, document| {
        let on_front = front(&surface, 0.48, 0.0);
        let on_side = side(&surface, 0.48, 0.0);
        assert!(on_front.uv.distance(on_side.uv) > 0.05);
        easel.begin(brush());
        let patches = easel.dab(&[(on_front, 1.0)]).unwrap();
        assert!((1..4).contains(&patches.len()));
        easel.dab(&[(on_side, 1.0)]).unwrap();
        for spot in [on_front, on_side] {
            assert!(is_near(easel.color_at(&spot), RED));
        }
        let far = front(&surface, -0.2, 0.3);
        assert!(is_near(easel.color_at(&far), Vec3::ONE));

        let sheet = easel.finish().unwrap();
        assert!(easel.finish().is_none());
        let picture = easel.picture();
        let mut painted = sheet.put_into(document).unwrap();
        assert!(painted.validate().is_empty());
        let renderer = rikka_image::Image::from_bytes(
            &painted.body.materials.images[&{
                let material = &painted.body.materials.materials[&wood().key];
                material.textures[&SLOT].image.key.clone()
            }]
                .bytes,
        );
        assert_eq!(renderer.unwrap().rgba8().to_vec(), picture);
        let paint = painted.body.materials.materials[&wood().key].paint.clone();
        let stack = layers(&paint.unwrap(), SLOT);
        assert_eq!(stack.len(), 1);
        assert_eq!(stack[0].name, "手描き");
        assert!(stack[0].drawing().is_some());

        painted = made(
            &painted,
            json!([
                { "op": "paint.layer", "material": "wood", "layer": "hand", "hidden": true },
            ]),
        );
        let paint = painted.body.materials.materials[&wood().key].paint.clone();
        assert!(layers(&paint.unwrap(), SLOT)[0].hidden);
        let gone = made(
            &painted,
            json!([{ "op": "paint.remove", "material": "wood", "layer": "hand" }]),
        );
        let (held, left) = (&painted.body.materials, &gone.body.materials);
        assert_eq!(left.images.len(), held.images.len() - 1);
    });
}

#[test]
fn opacity_caps_a_stroke_and_it_can_be_taken_back_or_erased() {
    let mut document = document();
    let surface = surface(&document, &wood(), None).unwrap();
    with_easel(&mut document, |easel, _| {
        let spot = front(&surface, 0.2, 0.2);
        let other = front(&surface, -0.2, 0.2);
        let before = easel.picture();
        let half = Brush {
            opacity: 0.5,
            is_mirrored: true,
            ..brush()
        };
        easel.begin(half);
        for _ in 0..4 {
            easel.dab(&[(spot, 1.0)]).unwrap();
        }
        for spot in [spot, other] {
            assert!(is_near(easel.color_at(&spot), Vec3::new(1.0, 0.5, 0.5)));
        }
        easel.cancel().unwrap();
        assert_eq!(easel.picture(), before);

        easel.fill(brush(), Some(&spot)).unwrap();
        assert!(easel.finish().is_some());
        assert!(is_near(easel.color_at(&other), RED));
        let beside = side(&surface, 0.0, 0.0);
        assert!(is_near(easel.color_at(&beside), Vec3::ONE));
        easel.begin(Brush {
            mode: Mode::Erase,
            ..brush()
        });
        easel.dab(&[(spot, 1.0)]).unwrap();
        assert!(is_near(easel.color_at(&spot), Vec3::ONE));
        assert!(is_near(easel.color_at(&other), RED));
    });
}

#[test]
fn a_trail_reaches_its_end_in_small_steps() {
    let mut trail = Trail::default();
    let samples = [Vec2::ZERO, Vec2::new(40.0, 0.0), Vec2::new(40.0, 40.0)];
    let mut places = Vec::new();
    for at in samples {
        places.extend(trail.go(at, 1.0, 2.0));
    }
    places.extend(trail.end(2.0));
    let steps = places.windows(2).map(|pair| pair[0].0.distance(pair[1].0));
    assert!(steps.fold(0.0, f32::max) < 4.5);
    assert_eq!(places.last().unwrap().0, samples[2]);
    let corner = places.iter().map(|(at, _)| at.distance(samples[1]));
    assert!(corner.fold(f32::INFINITY, f32::min) > 5.0);
}
