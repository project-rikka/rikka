use rikka_renderer::Renderer;
use rikka_renderer_3d::glam::{Mat4, Vec2, Vec3};
use rikka_renderer_3d::{
    Background, Builds, Camera, CameraWindow, Draw, Error, Frame, Indices, MAX_SCREENS,
    MaterialDesc, MaterialId, MaterialTemplate, MeshData, MeshId, OffscreenViewport, Outline,
    Screen, ShaderCompiler, Three, ToneMapping, UvFrame, Value, ViewportConfig,
};
use rikka_test_renderer::TestRenderer;

const SIZE: u32 = 32;

const FLAT: &str = r#"
import rikka;

struct Surface : ISurface<RikkaNoData> {
    [Color] [Default(1.0, 1.0, 1.0)] float3 tint;

    [constref]
    RikkaSurfaceData<RikkaNoData> evaluate(RikkaPixel pixel, RikkaContext context) {
        RikkaNoData data;
        data.unused = 0u;
        RikkaSurfaceData<RikkaNoData> s = rikka_surface_data(pixel, data);
        s.albedo = tint;
        return s;
    }
};

typealias Model = RikkaUnlitModel;
"#;

const SCREEN: &str = r#"
import rikka;

struct Surface : ISurface<RikkaNoData> {
    [Default(0)] uint screen;

    [constref]
    RikkaSurfaceData<RikkaNoData> evaluate(RikkaPixel pixel, RikkaContext context) {
        RikkaNoData data;
        data.unused = 0u;
        RikkaSurfaceData<RikkaNoData> s = rikka_surface_data(pixel, data);
        float4 shown = rikka_screen(context.frame, screen, pixel.uv, pixel.world_position);
        s.albedo = shown.rgb * shown.a;
        return s;
    }
};

typealias Model = RikkaUnlitModel;
"#;

const SOURCE_LINEAR: f32 = 0.2;

fn renderer() -> TestRenderer {
    rikka_test_renderer::renderer_3d("rikka-screen-test")
        .expect("a Vulkan 1.3 device with the mesh feature set is required for these tests")
}

fn compiler() -> ShaderCompiler {
    ShaderCompiler::with_builds(Builds::Drafts).expect("libslang loads")
}

fn quad(renderer: &mut Renderer, low: Vec2, high: Vec2) -> MeshId {
    let positions = [
        Vec3::new(low.x, low.y, 0.0),
        Vec3::new(high.x, low.y, 0.0),
        Vec3::new(high.x, high.y, 0.0),
        Vec3::new(low.x, high.y, 0.0),
    ];
    let uvs = [
        Vec2::new(0.0, 1.0),
        Vec2::new(1.0, 1.0),
        Vec2::new(1.0, 0.0),
        Vec2::new(0.0, 0.0),
    ];
    renderer
        .three()
        .create_mesh(&MeshData {
            positions: &positions,
            normals: &[Vec3::Z; 4],
            uvs: &uvs,
            indices: Some(Indices::U32(&[0, 1, 2, 0, 2, 3])),
            ..MeshData::default()
        })
        .expect("a quad")
}

fn camera_at(distance: f32) -> Camera {
    Camera::look_at(
        Vec3::new(0.0, 0.0, distance),
        Vec3::ZERO,
        Vec3::Y,
        1.0,
        1.0,
        0.05,
    )
}

fn frame(camera: Camera) -> Frame {
    let mut frame = Frame::new(camera);
    frame
        .background(Background::Transparent)
        .tone_mapping(ToneMapping::Clamp)
        .outline(Outline {
            enabled: false,
            ..Outline::default()
        });
    frame
}

fn offscreen(renderer: &mut Renderer) -> OffscreenViewport {
    OffscreenViewport::open(renderer, ViewportConfig::new(SIZE, SIZE).samples(1))
        .expect("a viewport")
}

fn flat(renderer: &mut Renderer, tint: Vec3) -> MaterialId {
    let template = compiler().template("flat", FLAT).expect("flat compiles");
    let desc = MaterialDesc::new(&template)
        .with("tint", tint)
        .expect("a tint");
    renderer.three().create_material(desc).expect("a material")
}

fn screen_template() -> MaterialTemplate {
    compiler()
        .template("screen", SCREEN)
        .expect("the screen helper compiles against the rikka library")
}

fn screen_material(renderer: &mut Renderer, template: &MaterialTemplate, slot: u32) -> MaterialId {
    let desc = MaterialDesc::new(template)
        .with("screen", Value::UInt(slot))
        .expect("a screen slot");
    renderer.three().create_material(desc).expect("a material")
}

fn split_source(renderer: &mut Renderer) -> (OffscreenViewport, Camera) {
    let red = flat(renderer, Vec3::new(SOURCE_LINEAR, 0.0, 0.0));
    let green = flat(renderer, Vec3::new(0.0, SOURCE_LINEAR, 0.0));
    let left = quad(renderer, Vec2::new(-5.0, -5.0), Vec2::new(0.0, 5.0));
    let right = quad(renderer, Vec2::new(0.0, -5.0), Vec2::new(5.0, 5.0));
    let camera = camera_at(4.0);
    let mut source = frame(camera);
    source
        .draw(Draw::new(left, red))
        .draw(Draw::new(right, green));
    let mut view = offscreen(renderer);
    renderer
        .three()
        .render(view.viewport_mut(), &source)
        .expect("the source view draws");
    (view, camera)
}

fn at(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let index = ((y * SIZE + x) * 4) as usize;
    [
        pixels[index],
        pixels[index + 1],
        pixels[index + 2],
        pixels[index + 3],
    ]
}

fn near(shown: [u8; 4], expected: [u8; 4]) -> bool {
    shown
        .iter()
        .zip(expected)
        .all(|(&shown, expected)| shown.abs_diff(expected) <= 3)
}

fn render(renderer: &mut Renderer, view: &mut OffscreenViewport, frame: &Frame) -> Vec<u8> {
    renderer
        .three()
        .render(view.viewport_mut(), frame)
        .expect("the frame draws");
    view.read_pixels(renderer).expect("pixels come back")
}

#[test]
fn uv_screen_shows_an_earlier_view_in_linear_colour() {
    let mut renderer = renderer();
    let (mut source, camera) = split_source(&mut renderer);
    let source_pixels = source.read_pixels(&mut renderer).expect("source pixels");
    let red = at(&source_pixels, 4, SIZE / 2);
    let green = at(&source_pixels, SIZE - 5, SIZE / 2);
    assert!(red[0] > 100 && red[0] < 150 && red[1] < 5, "{red:?}");
    assert!(
        green[1] > 100 && green[1] < 150 && green[0] < 5,
        "{green:?}"
    );

    let material = screen_material(&mut renderer, &screen_template(), 0);
    let panel = quad(&mut renderer, Vec2::new(-5.0, -5.0), Vec2::new(5.0, 5.0));
    let mut shown = frame(camera);
    shown
        .screen(0, Screen::uv(source.viewport_mut().texture()))
        .draw(Draw::new(panel, material));
    let mut view = offscreen(&mut renderer);
    let pixels = render(&mut renderer, &mut view, &shown);
    let (left, right) = (at(&pixels, 4, SIZE / 2), at(&pixels, SIZE - 5, SIZE / 2));
    assert!(
        near(left, red) && near(right, green),
        "the panel repeats the source's display colours, decoded to linear and encoded again: {left:?} {right:?} against {red:?} {green:?}"
    );
}

#[test]
fn projected_screen_maps_world_positions_through_the_given_camera() {
    let mut renderer = renderer();
    let (mut source, camera) = split_source(&mut renderer);
    let source_pixels = source.read_pixels(&mut renderer).expect("source pixels");
    let red = at(&source_pixels, 4, SIZE / 2);
    let green = at(&source_pixels, SIZE - 5, SIZE / 2);

    let material = screen_material(&mut renderer, &screen_template(), 3);
    let panel = quad(&mut renderer, Vec2::new(-5.0, -5.0), Vec2::new(5.0, 5.0));
    let mut shown = frame(camera_at(8.0));
    shown
        .screen(
            3,
            Screen::projected(source.viewport_mut().texture(), camera.view_projection()),
        )
        .draw(Draw::new(panel, material));
    let mut view = offscreen(&mut renderer);
    let pixels = render(&mut renderer, &mut view, &shown);
    let column = |world_x: f32| {
        let ndc = camera_at(8.0)
            .view_projection()
            .project_point3(Vec3::new(world_x, 0.0, 0.0));
        ((ndc.x * 0.5 + 0.5) * SIZE as f32) as u32
    };
    let cases = [
        (-1.0, red, "left of the seam"),
        (1.0, green, "right of the seam"),
        (-3.5, [0, 0, 0, 255], "outside the source camera"),
        (3.5, [0, 0, 0, 255], "outside the source camera"),
    ];
    for (world_x, expected, place) in cases {
        let shown = at(&pixels, column(world_x), SIZE / 2);
        assert!(
            near(shown, expected),
            "{place} at x = {world_x}: {shown:?}, expected {expected:?}"
        );
    }
}

#[test]
fn framed_screen_fits_the_source_and_leaves_bars_outside_it() {
    let mut renderer = renderer();
    let (mut source, camera) = split_source(&mut renderer);
    let source_pixels = source.read_pixels(&mut renderer).expect("source pixels");
    let red = at(&source_pixels, 4, SIZE / 2);
    let green = at(&source_pixels, SIZE - 5, SIZE / 2);

    let material = screen_material(&mut renderer, &screen_template(), 1);
    let panel = quad(&mut renderer, Vec2::new(-2.0, -2.0), Vec2::new(2.0, 2.0));
    let mut shown = frame(camera);
    shown
        .screen(
            1,
            Screen::framed(
                source.viewport_mut().texture(),
                UvFrame {
                    scale: Vec2::new(1.0, 2.0),
                    offset: Vec2::new(0.0, -0.5),
                },
            ),
        )
        .draw(Draw::new(panel, material));
    let mut view = offscreen(&mut renderer);
    let pixels = render(&mut renderer, &mut view, &shown);
    let place = |world: Vec2| {
        let ndc = camera
            .view_projection()
            .project_point3(Vec3::new(world.x, world.y, 0.0));
        (
            ((ndc.x * 0.5 + 0.5) * SIZE as f32) as u32,
            ((0.5 - ndc.y * 0.5) * SIZE as f32) as u32,
        )
    };
    let cases = [
        (Vec2::new(-1.0, 0.0), red, "inside the frame, left"),
        (Vec2::new(1.0, 0.0), green, "inside the frame, right"),
        (
            Vec2::new(-1.0, 1.6),
            [0, 0, 0, 255],
            "the bar above the frame",
        ),
        (
            Vec2::new(1.0, -1.6),
            [0, 0, 0, 255],
            "the bar below the frame",
        ),
    ];
    for (world, expected, case) in cases {
        let (x, y) = place(world);
        let shown = at(&pixels, x, y);
        assert!(
            near(shown, expected),
            "{case} at {world}: {shown:?}, expected {expected:?}"
        );
    }
}

#[test]
fn blank_missing_and_self_screens_show_black() {
    let mut renderer = renderer();
    let mut unrendered_view = offscreen(&mut renderer);
    let unrendered = unrendered_view.viewport_mut().texture();
    let template = screen_template();
    let panel = quad(&mut renderer, Vec2::new(-5.0, -5.0), Vec2::new(5.0, 5.0));
    let mut view = offscreen(&mut renderer);
    let own = view.viewport_mut().texture();
    let cases = [
        ("a blank slot", Some(Screen::BLANK), 0),
        ("the view's own output", Some(Screen::uv(own)), 0),
        ("a view never rendered", Some(Screen::uv(unrendered)), 0),
        ("a slot past the table", None, 5),
    ];
    for (case, screen, slot) in cases {
        let material = screen_material(&mut renderer, &template, slot);
        let mut shown = frame(camera_at(4.0));
        if let Some(screen) = screen {
            shown.screen(0, screen);
        }
        shown.draw(Draw::new(panel, material));
        let pixels = render(&mut renderer, &mut view, &shown);
        let centre = at(&pixels, SIZE / 2, SIZE / 2);
        assert!(near(centre, [0, 0, 0, 255]), "{case}: {centre:?}");
    }

    let mut beyond = frame(camera_at(4.0));
    beyond.screen(MAX_SCREENS, Screen::uv(own));
    assert!(matches!(
        renderer.three().render(view.viewport_mut(), &beyond),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn window_camera_frames_its_window_and_clips_at_its_plane() {
    let window = CameraWindow::new(
        Vec3::new(1.0, 2.0, -3.0),
        Vec3::new(0.8, 0.0, 0.6) * 1.5,
        Vec3::Y * 0.75,
    );
    let facing = Vec3::new(-0.6, 0.0, 0.8);
    let aside = Vec3::new(0.8, 0.0, 0.6) * 0.9 + Vec3::Y * 0.3;
    for side in [1.0, -1.0] {
        let distance = 2.0;
        let eye = window.center + facing * (side * distance) + aside;
        let camera = Camera::through_window(eye, &window).expect("a camera through the window");
        assert!(
            camera.projection.z_axis.x.abs() > 0.1,
            "an eye off the window's axis gets an asymmetric frustum"
        );
        let rotation = Mat4::from_cols(
            camera.view.x_axis,
            camera.view.y_axis,
            camera.view.z_axis,
            Vec3::ZERO.extend(1.0),
        );
        assert!(
            (rotation.determinant() - 1.0).abs() < 1e-4,
            "the view is a rotation without reflection"
        );
        let view_projection = camera.view_projection();
        let mut quadrants = Vec::new();
        for corner in window.corners() {
            let ndc = view_projection.project_point3(corner);
            assert!(
                (ndc.x.abs() - 1.0).abs() < 1e-4
                    && (ndc.y.abs() - 1.0).abs() < 1e-4
                    && (ndc.z - 1.0).abs() < 1e-4,
                "corner {corner} lands on an image corner on the near plane: {ndc}"
            );
            quadrants.push((ndc.x > 0.0, ndc.y > 0.0));
        }
        quadrants.sort_unstable();
        quadrants.dedup();
        assert_eq!(
            quadrants.len(),
            4,
            "the corners fill the four image corners"
        );
        assert!(
            (camera.near() - distance).abs() < 1e-4,
            "near {} is the eye's distance to the window plane",
            camera.near()
        );
        let toward_window = window.center - eye;
        let beyond = view_projection.project_point3(eye + toward_window * 1.5);
        let before = view_projection.project_point3(eye + toward_window * 0.5);
        assert!(
            beyond.z > 0.0 && beyond.z < 1.0,
            "behind the window is drawn: {beyond}"
        );
        assert!(
            before.z > 1.0,
            "between eye and window is clipped: {before}"
        );
    }
    assert!(
        Camera::through_window(window.center + Vec3::new(0.8, 0.0, 0.6), &window).is_none(),
        "an eye on the window plane has no view through it"
    );
}
