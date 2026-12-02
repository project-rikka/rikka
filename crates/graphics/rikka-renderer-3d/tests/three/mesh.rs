use crate::support::{SIZE, ambient_frame, flat, quad, read, renderer, viewport};
use rikka_renderer::Renderer;
use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{
    BuiltinTemplate, Draw, Indices, Light, MaterialDesc, MaterialTemplate, MeshData, MeshUpdate,
    ShadowQuality, ToneMapping, Value,
};

fn pixel(pixels: &[u8], width: usize, x: usize, y: usize) -> (u8, u8, u8, u8) {
    let i = (y * width + x) * 4;
    (pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3])
}

#[test]
fn quad_rasterizes_at_center() {
    let mut renderer = renderer();
    let mut view = viewport(&mut renderer, 1);
    let mesh = quad(&mut renderer, 0.0, 0.5);
    let material = flat(&mut renderer, [1.0, 0.0, 0.0, 1.0]);

    let mut frame = ambient_frame(1.0);
    frame.draw(Draw::new(mesh, material));
    let pixels = read(&mut renderer, &mut view, &frame);

    let (r, g, b, a) = pixel(&pixels, SIZE as usize, 64, 64);
    assert!(
        r > 200 && g < 60 && b < 60 && a > 200,
        "middle: {r},{g},{b},{a}"
    );
    assert_eq!(
        pixel(&pixels, SIZE as usize, 4, 4),
        (0, 0, 0, 255),
        "corner"
    );
}

#[test]
fn shadow_falls_without_self_shadowing() {
    let mut renderer = renderer();
    let mut view = viewport(&mut renderer, 1);
    let wall = quad(&mut renderer, -2.0, 4.0);
    let blocker = quad(&mut renderer, 0.0, 0.6);
    let white = flat(&mut renderer, [1.0, 1.0, 1.0, 1.0]);

    let build = |with_blocker: bool, shadows: ShadowQuality| {
        let mut frame = ambient_frame(0.0);
        frame.light(
            Light::directional(Vec3::new(0.0, -0.6, -1.0))
                .intensity(4.0)
                .shadow(shadows),
        );
        frame.draw(Draw::new(wall, white));
        if with_blocker {
            frame.draw(Draw::new(blocker, white));
        }
        frame
    };

    let plain = read(&mut renderer, &mut view, &build(false, ShadowQuality::None));
    let alone = read(
        &mut renderer,
        &mut view,
        &build(false, ShadowQuality::Medium),
    );
    let blocked = read(
        &mut renderer,
        &mut view,
        &build(true, ShadowQuality::Medium),
    );

    const IN_SHADOW: usize = 96;
    const BELOW_SHADOW: usize = 120;
    const ABOVE_CASTER: usize = 24;

    let at = |pixels: &[u8], row: usize| pixel(pixels, SIZE as usize, 64, row).0;

    for row in [ABOVE_CASTER, IN_SHADOW, BELOW_SHADOW] {
        assert!(
            at(&plain, row) > 200,
            "row {row} is lit: {}",
            at(&plain, row)
        );
        assert_eq!(
            at(&alone, row),
            at(&plain, row),
            "row {row}: a wall does not shadow itself"
        );
    }

    assert_eq!(at(&blocked, IN_SHADOW), 0, "the band under the caster");
    assert!(
        at(&blocked, BELOW_SHADOW) > 200,
        "past the shadow's reach: {}",
        at(&blocked, BELOW_SHADOW)
    );
    assert!(
        at(&blocked, ABOVE_CASTER) > 200,
        "above the caster, where a mirrored map would put the shadow: {}",
        at(&blocked, ABOVE_CASTER)
    );
}

#[test]
fn pick_returns_frontmost_object() {
    let mut renderer = renderer();
    let mut view = viewport(&mut renderer, 4);
    let far = quad(&mut renderer, -1.0, 0.9);
    let near = quad(&mut renderer, 1.0, 0.5);
    let material = flat(&mut renderer, [1.0, 1.0, 1.0, 1.0]);

    let mut frame = ambient_frame(1.0);
    frame.draw(Draw::new(far, material).object_id(7));
    frame.draw(Draw::new(near, material).object_id(9));
    renderer
        .three()
        .render(&mut view, &frame)
        .expect("a 3D frame draws");

    let middle = renderer
        .three()
        .pick(&view, 64, 64, 1, 1)
        .expect("a pick answers");
    assert_eq!(middle.at(64, 64), Some(9), "the near quad");

    let corner = renderer
        .three()
        .pick(&view, 2, 2, 1, 1)
        .expect("a pick answers");
    assert_eq!(corner.at(2, 2), None, "empty space");

    let outside = renderer
        .three()
        .pick(&view, -4, -4, 1, 1)
        .expect("a pick answers");
    assert_eq!(outside.area().width * outside.area().height, 0, "outside");
    assert_eq!(outside.at(-4, -4), None, "outside");
}

fn corners(offset: Vec3) -> [Vec3; 4] {
    [
        Vec3::new(-0.5, -0.5, 0.0) + offset,
        Vec3::new(0.5, -0.5, 0.0) + offset,
        Vec3::new(0.5, 0.5, 0.0) + offset,
        Vec3::new(-0.5, 0.5, 0.0) + offset,
    ]
}

#[test]
fn mesh_update_moves_vertices_bounds_and_colors() {
    let mut renderer = renderer();
    let mut view = viewport(&mut renderer, 1);
    let away = Vec3::new(200.0, 0.0, 0.0);
    let mesh = renderer
        .three()
        .create_mesh(&MeshData {
            positions: &corners(away),
            normals: &[Vec3::Z; 4],
            colors: &[[200, 30, 90, 255]; 4],
            indices: Some(Indices::U32(&[0, 1, 2, 0, 2, 3])),
            ..MeshData::default()
        })
        .expect("a quad");
    let painted = renderer
        .three()
        .create_material(
            MaterialDesc::new(&MaterialTemplate::builtin(BuiltinTemplate::Unlit))
                .with("vertex_color", Value::Enum("srgb".into()))
                .expect("the unlit template reads vertex colours"),
        )
        .expect("a material");
    let middle = |renderer: &mut Renderer, view: &mut rikka_renderer_3d::Viewport| {
        let mut frame = ambient_frame(1.0);
        frame.tone_mapping(ToneMapping::Clamp);
        frame.draw(Draw::new(mesh, painted));
        let pixels = read(renderer, view, &frame);
        pixel(&pixels, SIZE as usize, 64, 64)
    };
    assert_eq!(middle(&mut renderer, &mut view), (0, 0, 0, 255), "far away");

    renderer
        .three()
        .update_mesh(
            mesh,
            &MeshUpdate {
                positions: &corners(Vec3::ZERO),
                ..MeshUpdate::default()
            },
        )
        .expect("a position update");
    let (r, g, b, _) = middle(&mut renderer, &mut view);
    assert!(
        r.abs_diff(200) <= 1 && g.abs_diff(30) <= 1 && b.abs_diff(90) <= 1,
        "moved into view and no longer culled by its old bounds: {r},{g},{b}"
    );

    renderer
        .three()
        .update_mesh(
            mesh,
            &MeshUpdate {
                first: 0,
                colors: &[[10, 220, 140, 255]; 4],
                ..MeshUpdate::default()
            },
        )
        .expect("a colour update");
    let (r, g, b, _) = middle(&mut renderer, &mut view);
    assert!(
        r.abs_diff(10) <= 1 && g.abs_diff(220) <= 1 && b.abs_diff(140) <= 1,
        "recoloured in place: {r},{g},{b}"
    );

    renderer
        .three()
        .replace_mesh_indices(mesh, Indices::U16(&[0, 1, 2]), &[])
        .expect("new topology");
    let mut frame = ambient_frame(1.0);
    frame.draw(Draw::new(mesh, painted));
    let pixels = read(&mut renderer, &mut view, &frame);
    assert_ne!(
        pixel(&pixels, SIZE as usize, 80, 72),
        (0, 0, 0, 255),
        "kept triangle"
    );
    assert_eq!(
        pixel(&pixels, SIZE as usize, 48, 56),
        (0, 0, 0, 255),
        "dropped triangle"
    );
}
