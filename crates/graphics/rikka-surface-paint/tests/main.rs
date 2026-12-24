use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use glam::{Quat, Vec2, Vec3, Vec4};
use rikka_mesh_build::{Cap, loft};
use rikka_model_core::PartSlot;
use rikka_rk3d::*;
use rikka_spatial::Ray;
use rikka_surface_paint::{Area, Canvas, Drawing, Error, Painted, Surface, carry};

const SIZE: u32 = 64;
const RED: Vec4 = Vec4::new(1.0, 0.0, 0.0, 1.0);
const BLUE: Vec4 = Vec4::new(0.0, 0.0, 1.0, 1.0);

fn key(text: &str) -> Key {
    Key::new(text).expect("a key")
}

fn board() -> Document {
    let row = |height: f32| {
        (0..=8)
            .map(|at| Vec3::new(at as f32 / 8.0, height, 0.0))
            .collect()
    };
    let rows: Vec<Vec<Vec3>> = (0..=8).map(|at| row(at as f32 / 8.0)).collect();
    let polymesh = loft(&rows, None, false, Cap::Open, Cap::Open)
        .and_then(|sheet| sheet.build("uv"))
        .expect("a board");
    let mut mesh = Mesh::from_polymesh(&polymesh, Lineage([1; 16]));
    let left: Vec<u32> = (0..mesh.face_count())
        .filter(|&face| {
            mesh.face_corners(face)
                .all(|corner| mesh.positions[mesh.corners[corner] as usize].x <= 0.5)
        })
        .map(|face| mesh.faces[face])
        .collect();
    mesh.regions.insert(
        key("left"),
        Region {
            name: "Left".to_owned(),
            faces: left.into(),
        },
    );
    let mut definition = PartDefinition::new("Board", PartSlot::Other);
    definition.materials = vec![PartMaterial {
        key: key("front"),
        material: "body#wood".parse().expect("a name"),
    }];
    let mut document = Document::new(ModelInfo::new(ModelId([2; 16]), ModelKind::Prop, "Board"));
    document.body.materials.materials = BTreeMap::from([(key("wood"), Material::new("Wood"))]);
    let part = Part::new(definition, mesh);
    document.body.parts.insert(key("board"), Arc::new(part));
    document
}

fn paint(nodes: Vec<(&str, PaintNode)>) -> Paint {
    let last = key(nodes.last().expect("a node").0);
    Paint {
        size: SIZE,
        uv: None,
        nodes: nodes
            .into_iter()
            .map(|(name, node)| (key(name), node))
            .collect(),
        outputs: BTreeMap::from([(TextureSlot::BaseColor, last)]),
        baked: None,
    }
}

fn baked(document: &Document, paint: &Paint) -> Painted {
    let renderer = rikka_test_renderer::compute_renderer("surface-paint").expect("a renderer");
    let compute = renderer.gpu().compute().expect("compute");
    let wood: ElementRef = "body#wood".parse().expect("a name");
    Canvas::new(document, &wood, paint)
        .expect("a canvas")
        .bake(&compute, document, &Scope::Owner(Owner::Body), paint)
        .expect("pictures")
        .remove(&TextureSlot::BaseColor)
        .expect("a base color")
}

fn pixel(painted: &Painted, u: f32, v: f32) -> [u8; 4] {
    let x = (u * SIZE as f32) as usize;
    let y = ((1.0 - v) * SIZE as f32) as usize;
    let at = (y * SIZE as usize + x) * 4;
    painted.rgba[at..at + 4].try_into().expect("a pixel")
}

fn facing(width: f32) -> PaintView {
    PaintView {
        center: Vec3::new(0.5, 0.5, 0.0),
        turn: Quat::IDENTITY,
        width,
        height: width,
        distance: None,
    }
}

fn over(base: &str, top: &str, mask: Option<&str>) -> PaintNode {
    PaintNode::Blend {
        base: key(base),
        top: key(top),
        mask: mask.map(key),
        mode: PaintBlend::Normal,
        opacity: 1.0,
        name: String::new(),
        hidden: false,
    }
}

#[test]
fn layers_land_where_the_surface_is() {
    let circle = PaintNode::Shape {
        view: facing(1.0),
        outline: Outline::Ellipse {
            center: Vec2::new(0.25, 0.25),
            radii: Vec2::splat(0.15),
            angle: 0.0,
        },
        line: None,
        softness: 0.0,
        color: Vec4::ONE,
        most_angle: 80.0,
    };
    let stroke = PaintNode::Stroke {
        points: [0.1, 0.9]
            .map(|x| StrokePoint {
                position: Vec3::new(x, 0.1, 0.0),
                width: 0.08,
            })
            .to_vec(),
        closed: false,
        softness: 0.0,
        color: Vec4::new(0.0, 1.0, 0.0, 1.0),
    };
    let paint = paint(vec![
        ("red", PaintNode::Color { color: RED }),
        ("blue", PaintNode::Color { color: BLUE }),
        (
            "left",
            PaintNode::Region {
                regions: BTreeSet::from([key("left")]),
            },
        ),
        ("circle", circle),
        ("stroke", stroke),
        ("halves", over("red", "blue", Some("left"))),
        ("dotted", over("halves", "circle", None)),
        ("z-all", over("dotted", "stroke", None)),
    ]);
    let painted = baked(&board(), &paint);
    assert_eq!(pixel(&painted, 0.2, 0.5), [0, 0, 255, 255]);
    assert_eq!(pixel(&painted, 0.9, 0.5), [255, 0, 0, 255]);
    assert_eq!(pixel(&painted, 0.75, 0.75), [255, 255, 255, 255]);
    assert_eq!(pixel(&painted, 0.75, 0.55), [255, 0, 0, 255]);
    assert_eq!(pixel(&painted, 0.5, 0.1), [0, 255, 0, 255]);
}

#[test]
fn an_image_thrown_from_the_front_keeps_its_way_up() {
    let mut document = board();
    let mut picture = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            picture.extend(match (y < 4, x < 4) {
                (true, true) => [255u8, 0, 0, 255],
                (true, false) => [0, 255, 0, 255],
                _ => [0, 0, 255, 255],
            });
        }
    }
    let bytes = rikka_image::Image::from_rgba8(8, 8, picture)
        .and_then(|image| image.encode(rikka_image::Png))
        .expect("a png");
    document.body.materials.images.insert(
        key("photo"),
        Image {
            name: "Photo".to_owned(),
            format: ImageFormat::Png,
            bytes: bytes.into(),
        },
    );
    let thrown = |hidden: bool| {
        paint(vec![(
            "thrown",
            PaintNode::Projection {
                image: "#photo".parse().expect("a name"),
                view: facing(1.0),
                most_angle: 80.0,
                hidden,
            },
        )])
    };
    for hidden in [false, true] {
        let painted = baked(&document, &thrown(hidden));
        assert_eq!(pixel(&painted, 0.2, 0.8), [255, 0, 0, 255], "{hidden}");
        assert_eq!(pixel(&painted, 0.8, 0.8), [0, 255, 0, 255], "{hidden}");
        assert_eq!(pixel(&painted, 0.5, 0.2), [0, 0, 255, 255], "{hidden}");
    }
}

#[test]
fn the_digest_follows_the_recipe_and_the_surface() {
    let document = board();
    let wood: ElementRef = "body#wood".parse().expect("a name");
    let home = Scope::Owner(Owner::Body);
    let digest = |document: &Document, paint: &Paint| {
        rikka_surface_paint::digest(document, &wood, &home, paint).expect("a digest")
    };
    let red = paint(vec![("all", PaintNode::Color { color: RED })]);
    let first = digest(&document, &red);
    let mut known = red.clone();
    known.baked = Some(first);
    assert_eq!(first, digest(&document, &known));
    let blue = paint(vec![("all", PaintNode::Color { color: BLUE })]);
    assert_ne!(first, digest(&document, &blue));
    let mut moved = document.clone();
    let board = "body/board".parse().expect("a part");
    let part = moved.part_mut(&board).expect("the board");
    part.mesh.positions.edit()[0].z = 0.1;
    assert_ne!(first, digest(&moved, &red));

    let nowhere = paint(vec![(
        "all",
        PaintNode::Region {
            regions: BTreeSet::from([key("sleeve")]),
        },
    )]);
    assert!(matches!(
        Canvas::new(&document, &wood, &nowhere),
        Err(Error::NoRegion(region)) if region == key("sleeve")
    ));
}

fn wood() -> ElementRef {
    "body#wood".parse().expect("a name")
}

fn image_of(pixels: Vec<[u8; 4]>) -> Image {
    let size = pixels.len().isqrt() as u32;
    let image = rikka_image::Image::from_rgba8(size, size, pixels.into_flattened()).unwrap();
    Image {
        name: "Drawn".to_owned(),
        format: ImageFormat::Png,
        bytes: image.encode(rikka_image::Png).unwrap().into(),
    }
}

/// A board painted red with an empty sheet to draw on above.
fn drawable() -> (Document, Paint) {
    let mut document = board();
    let images = &mut document.body.materials.images;
    images.insert(key("sheet"), image_of(vec![[0; 4]]));
    let sheet = PaintNode::Image {
        image: "body#sheet".parse().unwrap(),
        follows: true,
    };
    let paint = paint(vec![
        ("red", PaintNode::Color { color: RED }),
        ("sheet", sheet),
        ("z-all", over("red", "sheet", None)),
    ]);
    let materials = &mut document.body.materials.materials;
    materials.get_mut(&key("wood")).unwrap().paint = Some(Box::new(paint.clone()));
    (document, paint)
}

#[test]
fn drawing_works_out_only_what_changed_and_comes_to_the_same() {
    let (mut document, paint) = drawable();
    let renderer = rikka_test_renderer::compute_renderer("surface-paint").expect("a renderer");
    let compute = renderer.gpu().compute().expect("compute");
    let home = Scope::Owner(Owner::Body);
    let canvas = || Canvas::new(&document, &wood(), &paint).unwrap();
    let mut drawing =
        Drawing::new(canvas(), &compute, &document, &home, &paint, &key("sheet")).unwrap();
    let surface = drawing.surface();

    let ray = Ray::new(Vec3::new(0.25, 0.25, 2.0), Vec3::NEG_Z).unwrap();
    let spot = surface.hit(&ray).unwrap();
    assert!(spot.at.distance(Vec3::new(0.25, 0.25, 0.0)) < 1e-5);
    let above = surface.at_uv(spot.uv).unwrap();
    assert!(above.at.distance(spot.at) < 1e-4);
    let near = drawing.near(spot.at, 0.1);
    assert!(near.iter().all(|near| near.distance <= 0.1));
    let blue: Vec<(u32, [u8; 4])> = near
        .iter()
        .map(|near| (near.texel, [0, 0, 255, 255]))
        .collect();
    let areas = drawing.draw(&blue).unwrap();
    let place = |area: &Area| (area.origin, area.extent);
    assert_eq!(
        areas.iter().map(place).collect::<Vec<_>>(),
        [([0; 2], [SIZE; 2])]
    );
    assert!(drawing.draw(&[]).unwrap().is_empty());

    let slot = TextureSlot::BaseColor;
    let live = drawing.outputs()[&slot].clone();
    assert_eq!(drawing.chart(&spot).len(), drawing.everywhere().count());
    let drawn = drawing.drawn().to_vec();
    drop((drawing, compute, renderer));
    let images = &mut document.body.materials.images;
    images.insert(key("sheet"), image_of(drawn));
    let whole = baked(&document, &paint);
    assert_eq!(live.as_flattened(), whole.rgba);
    assert_eq!(pixel(&whole, spot.uv.x, spot.uv.y), [0, 0, 255, 255]);
    assert_eq!(pixel(&whole, 0.8, 0.8), [255, 0, 0, 255]);
}

#[test]
fn what_is_drawn_stays_on_the_surface_when_the_map_changes() {
    let (mut document, paint) = drawable();
    let left_is_blue = (0..SIZE * SIZE)
        .map(|place| match place % SIZE < SIZE / 2 {
            true => [0, 0, 255, 255],
            false => [0, 255, 0, 255],
        })
        .collect();
    let images = &mut document.body.materials.images;
    images.insert(key("sheet"), image_of(left_is_blue));
    let place: PartRef = "body/board".parse().unwrap();
    let before = document.clone();
    assert!(carry(&before, &mut document).unwrap().is_empty());

    let mesh = &mut document.part_mut(&place).unwrap().mesh;
    for uv in mesh.uv_maps[0].values.edit().iter_mut() {
        *uv = Vec2::new(uv.y, 1.0 - uv.x);
    }
    let moved = carry(&before, &mut document).unwrap();
    assert_eq!(moved, ["body#sheet".parse().unwrap()]);
    let painted = baked(&document, &paint);
    assert_eq!(pixel(&painted, 0.5, 0.9), [0, 0, 255, 255]);
    assert_eq!(pixel(&painted, 0.5, 0.1), [0, 255, 0, 255]);

    let mut cut = before.clone();
    let part = cut.part_mut(&place).unwrap();
    let mut mesh = part.mesh.to_polymesh();
    let stays: Vec<bool> = (0..mesh.face_count()).map(|face| face % 2 == 0).collect();
    mesh.retain_faces(&stays);
    let map = mesh.uv_maps.names[0].clone();
    for uv in mesh.uv_map_mut(&map).unwrap() {
        *uv *= 0.5;
    }
    part.mesh = Mesh::from_polymesh(&mesh, Lineage([9; 16]));
    assert_eq!(carry(&before, &mut cut).unwrap().len(), 1);
    let painted = baked(&cut, &paint);
    let spot = Surface::new(Canvas::new(&cut, &wood(), &paint).unwrap());
    for (x, color) in [(0.06, [0, 0, 255, 255]), (0.8, [0, 255, 0, 255])] {
        let ray = Ray::new(Vec3::new(x, 0.06, 2.0), Vec3::NEG_Z).unwrap();
        let uv = spot.hit(&ray).unwrap().uv;
        assert_eq!(pixel(&painted, uv.x, uv.y), color, "{x}");
    }
}
