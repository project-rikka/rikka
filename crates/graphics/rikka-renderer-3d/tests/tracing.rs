use rikka_gpu::Capability;
use rikka_renderer::{Node, OffscreenTarget, Renderer, Scene};
use rikka_renderer_3d::Error;
use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::{Vec2, Vec3, Vec4};
use rikka_renderer_3d::{
    Antialiasing, Background, Camera, Denoise, Draw, Environment, Frame, Indices, Light, Look,
    MaterialDesc, MaterialId, MaterialState, MaterialTemplate, MeshData, MeshId,
    NITS_PER_RADIANCE_UNIT, Outline, Resampling, ShaderCompiler, ShadowQuality, TemplateReadiness,
    Tier, ToneMapping, Viewport, ViewportConfig,
};
use rikka_test_renderer::TestRenderer;
use rikka_types::{Color, Rect};

const SIZE: u32 = 128;
const BACKGROUND: f32 = 2.0;

const FIRST_BUILD_CELLS: u32 = 600;

fn traced_renderer() -> TestRenderer {
    let renderer = rikka_test_renderer::ray_renderer("rikka-ray-test")
        .expect("a Vulkan 1.3 device with the mesh feature set is required for these tests");
    assert!(
        renderer.gpu().traces_rays(),
        "these tests need a GPU with acceleration structures and ray queries"
    );
    renderer
}

fn raster_renderer() -> TestRenderer {
    rikka_test_renderer::renderer_3d("rikka-ray-fallback-test")
        .expect("a Vulkan 1.3 device with the mesh feature set is required for these tests")
}

fn quad(renderer: &mut Renderer, corners: [Vec3; 4]) -> MeshId {
    let normal = (corners[1] - corners[0])
        .cross(corners[3] - corners[0])
        .normalize();
    let uvs = [
        Vec2::new(0.0, 0.0),
        Vec2::new(1.0, 0.0),
        Vec2::new(1.0, 1.0),
        Vec2::new(0.0, 1.0),
    ];
    renderer
        .three()
        .create_mesh(&MeshData {
            positions: &corners,
            normals: &[normal; 4],
            tangents: &[Vec4::new(1.0, 0.0, 0.0, 1.0); 4],
            uvs: &uvs,
            indices: Some(Indices::U32(&[0, 1, 2, 0, 2, 3])),
            ..MeshData::default()
        })
        .expect("a quad")
}

fn tessellated(renderer: &mut Renderer, corners: [Vec3; 4], cells: u32) -> MeshId {
    let normal = (corners[1] - corners[0])
        .cross(corners[3] - corners[0])
        .normalize();
    let side = cells + 1;
    let mut positions = Vec::with_capacity((side * side) as usize);
    let mut uvs = Vec::with_capacity(positions.capacity());
    for row in 0..side {
        for column in 0..side {
            let uv = Vec2::new(column as f32, row as f32) / cells as f32;
            let near = corners[0].lerp(corners[1], uv.x);
            let far = corners[3].lerp(corners[2], uv.x);
            positions.push(near.lerp(far, uv.y));
            uvs.push(uv);
        }
    }
    let mut indices = Vec::with_capacity((cells * cells * 6) as usize);
    for row in 0..cells {
        for column in 0..cells {
            let at = row * side + column;
            indices.extend([at, at + 1, at + side + 1, at, at + side + 1, at + side]);
        }
    }
    renderer
        .three()
        .create_mesh(&MeshData {
            positions: &positions,
            normals: &vec![normal; positions.len()],
            tangents: &vec![Vec4::new(1.0, 0.0, 0.0, 1.0); positions.len()],
            uvs: &uvs,
            indices: Some(Indices::U32(&indices)),
            ..MeshData::default()
        })
        .expect("a tessellated quad")
}

fn floor(renderer: &mut Renderer, half: f32) -> MeshId {
    quad(
        renderer,
        [
            Vec3::new(-half, 0.0, half),
            Vec3::new(half, 0.0, half),
            Vec3::new(half, 0.0, -half),
            Vec3::new(-half, 0.0, -half),
        ],
    )
}

fn material(renderer: &mut Renderer, albedo: Vec3) -> MaterialId {
    let desc: MaterialDesc = rikka_test_renderer_3d::standard(
        albedo.extend(1.0),
        MaterialState::opaque().double_sided(),
    )
    .with("specular_roughness", 0.9)
    .expect("standard parameters");
    renderer.three().create_material(desc).expect("a material")
}

fn quiet() -> Look {
    let mut look = rikka_test_renderer_3d::minimal_look();
    look.environment = Environment::None;
    look.shadows.screen.strength = 0.0;
    look
}

fn framed(camera: Camera, look: Look, draws: &[Draw]) -> Frame {
    let mut frame = Frame::new(camera);
    frame
        .background(Background::Color(Vec3::ZERO))
        .tone_mapping(ToneMapping::Clamp)
        .ambient(Vec3::splat(0.03))
        .time(1.0)
        .look(look)
        .outline(Outline {
            enabled: false,
            ..Outline::default()
        });
    frame.draws(draws.iter().cloned());
    frame
}

struct Shots {
    viewport: Viewport,
    target: OffscreenTarget,
}

impl Shots {
    fn new(renderer: &mut Renderer) -> Self {
        Self::antialiased(renderer, Antialiasing::Multisample)
    }

    fn antialiased(renderer: &mut Renderer, antialiasing: Antialiasing) -> Self {
        Self {
            viewport: renderer
                .three()
                .create_viewport(
                    ViewportConfig::new(SIZE, SIZE)
                        .samples(1)
                        .antialiasing(antialiasing),
                )
                .expect("a viewport"),
            target: renderer
                .create_target(SIZE, SIZE)
                .expect("an offscreen target"),
        }
    }

    fn render(&mut self, renderer: &mut Renderer, frame: &Frame) -> rikka_renderer_3d::Result<()> {
        renderer.three().render(&mut self.viewport, frame)
    }

    fn read(&mut self, renderer: &mut Renderer, frame: &Frame) -> Vec<u8> {
        self.render(renderer, frame).expect("a 3D frame draws");
        let mut scene = Scene::new();
        scene.set_background(Color::rgb(0.0, 0.0, 0.0));
        scene.insert(Node::image(
            Rect::new(0.0, 0.0, SIZE as f32, SIZE as f32),
            self.viewport.texture(),
        ));
        renderer
            .draw(&mut scene, &mut self.target)
            .expect("a 2D frame draws");
        renderer
            .read_pixels(&mut self.target)
            .expect("pixels come back")
    }

    fn settle(&mut self, renderer: &mut Renderer, frame: &Frame, frames: usize) -> Vec<u8> {
        for _ in 1..frames {
            self.render(renderer, frame).expect("a 3D frame draws");
        }
        self.read(renderer, frame)
    }

    fn built(
        &mut self,
        renderer: &mut Renderer,
        frame: &Frame,
        template: &MaterialTemplate,
    ) -> Vec<u8> {
        rikka_test_renderer_3d::built(template, || self.read(renderer, frame))
    }
}

fn rgb(pixels: &[u8], (x, y): (usize, usize)) -> Vec3 {
    let mut sum = Vec3::ZERO;
    for dy in 0..3 {
        for dx in 0..3 {
            let i = ((y + dy - 1) * SIZE as usize + x + dx - 1) * 4;
            sum += Vec3::new(
                f32::from(pixels[i]),
                f32::from(pixels[i + 1]),
                f32::from(pixels[i + 2]),
            );
        }
    }
    sum / 9.0
}

fn brightness(pixels: &[u8], at: usize) -> f32 {
    let i = at * 4;
    (f32::from(pixels[i]) + f32::from(pixels[i + 1]) + f32::from(pixels[i + 2])) / 3.0
}

fn linear_brightness(pixels: &[u8], at: usize) -> f32 {
    let decode = |byte: u8| {
        let encoded = f32::from(byte) / 255.0;
        match encoded <= 0.04045 {
            true => encoded / 12.92,
            false => ((encoded + 0.055) / 1.055).powf(2.4),
        }
    };
    let i = at * 4;
    (decode(pixels[i]) + decode(pixels[i + 1]) + decode(pixels[i + 2])) * 255.0 / 3.0
}

fn pixel_of(camera: &Camera, world: Vec3) -> (usize, usize) {
    let clip = camera.view_projection() * world.extend(1.0);
    let ndc = clip.truncate() / clip.w;
    (
        ((ndc.x * 0.5 + 0.5) * SIZE as f32) as usize,
        ((ndc.y * 0.5 + 0.5) * SIZE as f32) as usize,
    )
}

fn shadowed(pixels: &[u8]) -> Vec<bool> {
    let levels: Vec<f32> = (0..(SIZE * SIZE) as usize)
        .map(|at| brightness(pixels, at))
        .collect();
    let lit = levels.iter().copied().fold(0.0, f32::max);
    levels
        .iter()
        .map(|&level| level > BACKGROUND && level < lit * 0.5)
        .collect()
}

fn mismatch(a: &[bool], b: &[bool]) -> f32 {
    let differing = a.iter().zip(b).filter(|(a, b)| a != b).count();
    differing as f32 / a.len() as f32
}

fn overhead() -> Camera {
    Camera::look_at(
        Vec3::new(-1.0, 5.0, 4.0),
        Vec3::new(0.6, 0.0, 0.0),
        Vec3::Y,
        0.9,
        1.0,
        0.05,
    )
}

fn sun() -> Light {
    Light::directional(Vec3::new(1.0, -1.0, 0.3))
        .intensity(3.0)
        .shadow(ShadowQuality::High)
}

fn shadow_look(tier: Tier) -> Look {
    let mut look = quiet();
    look.shadows.tier = tier;
    look
}

#[test]
fn ray_traced_shadow_covers_what_the_shadow_map_covers() {
    let mut renderer = traced_renderer();
    let ground = floor(&mut renderer, 3.0);
    let blocker = tessellated(
        &mut renderer,
        [
            Vec3::new(-0.6, 1.0, 0.6),
            Vec3::new(0.6, 1.0, 0.6),
            Vec3::new(0.6, 1.0, -0.6),
            Vec3::new(-0.6, 1.0, -0.6),
        ],
        FIRST_BUILD_CELLS,
    );
    let grey = material(&mut renderer, Vec3::splat(0.7));
    let draws = [Draw::new(ground, grey), Draw::new(blocker, grey)];
    let camera = overhead();
    let mut shots = Shots::new(&mut renderer);
    let frames = |tier| {
        let mut frame = framed(camera, shadow_look(tier), &draws);
        frame.light(sun());
        frame
    };
    let mapped = shadowed(&shots.settle(&mut renderer, &frames(Tier::ScreenSpace), 4));
    let traced = shadowed(&shots.settle(&mut renderer, &frames(Tier::RayTraced), 12));
    let covered = traced.iter().filter(|&&dark| dark).count() as f32 / traced.len() as f32;
    assert!(covered > 0.015, "the blocker casts a shadow: {covered}");
    let differing = mismatch(&mapped, &traced);
    assert!(
        differing < 0.03,
        "{differing} of the pixels disagree between the shadow map and the traced shadow"
    );
}

const SHIFTED: &str = r#"
import rikka;

struct Surface : ISurface<RikkaStandardData>, IVertex {
    [Default(0.0)] float shift;
    [Role("displacement")] [Default(2.0)] float reach;

    [constref]
    RikkaSurfaceData<RikkaStandardData> evaluate(RikkaPixel pixel, RikkaContext context) {
        RikkaStandardData data;
        data.metallic = 0.0;
        data.roughness = 1.0;
        RikkaSurfaceData<RikkaStandardData> s = rikka_surface_data(pixel, data);
        s.albedo = float3(0.7);
        return s;
    }

    [constref]
    void deform(inout RikkaVertex vertex, RikkaContext context, float time) {
        vertex.world_position.x += shift;
    }
};

typealias Model = RikkaStandardModel;
"#;

#[test]
fn ray_traced_view_optimizes_its_traced_variants_when_it_appears() {
    let mut renderer = traced_renderer();
    let ground = floor(&mut renderer, 3.0);
    let blocker = quad(
        &mut renderer,
        [
            Vec3::new(-0.5, 1.0, 0.5),
            Vec3::new(0.5, 1.0, 0.5),
            Vec3::new(0.5, 1.0, -0.5),
            Vec3::new(-0.5, 1.0, -0.5),
        ],
    );
    let template = ShaderCompiler::new()
        .expect("libslang loads")
        .template("shifted", SHIFTED)
        .expect("a vertex hook compiles");
    let shifted = renderer
        .three()
        .create_material(
            MaterialDesc::new(&template)
                .state(MaterialState::opaque().double_sided())
                .with("shift", 0.0)
                .expect("the template declares shift"),
        )
        .expect("a shifted material");
    let camera = overhead();
    let mut shots = Shots::new(&mut renderer);
    let frames = |tier| {
        let mut frame = framed(camera, shadow_look(tier), &[Draw::new(ground, shifted)]);
        frame.light(sun());
        frame.draw(Draw::new(blocker, shifted));
        frame
    };
    let mapped = shadowed(&shots.built(&mut renderer, &frames(Tier::ScreenSpace), &template));
    shots.read(&mut renderer, &frames(Tier::RayTraced));
    assert!(
        matches!(template.readiness(), TemplateReadiness::Drawable),
        "the traced variants wait for their optimized build"
    );
    let traced = shadowed(&shots.built(&mut renderer, &frames(Tier::RayTraced), &template));
    let covered = traced.iter().filter(|&&dark| dark).count() as f32 / traced.len() as f32;
    assert!(
        covered > 0.015,
        "the blocker casts a traced shadow: {covered}"
    );
    let differing = mismatch(&mapped, &traced);
    assert!(
        differing < 0.03,
        "{differing} of the pixels disagree between the shadow map and the traced shadow"
    );
}

struct Cornell {
    draws: Vec<Draw>,
    camera: Camera,
}

fn cornell(renderer: &mut Renderer) -> Cornell {
    let red = material(renderer, Vec3::new(0.75, 0.04, 0.04));
    cornell_with(renderer, red)
}

fn cornell_with(renderer: &mut Renderer, red: MaterialId) -> Cornell {
    let white = material(renderer, Vec3::splat(0.75));
    let green = material(renderer, Vec3::new(0.04, 0.75, 0.04));
    let p = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let walls = [
        (
            [
                p(-1., 0., 1.),
                p(1., 0., 1.),
                p(1., 0., -1.),
                p(-1., 0., -1.),
            ],
            white,
        ),
        (
            [
                p(-1., 2., -1.),
                p(1., 2., -1.),
                p(1., 2., 1.),
                p(-1., 2., 1.),
            ],
            white,
        ),
        (
            [
                p(-1., 0., -1.),
                p(1., 0., -1.),
                p(1., 2., -1.),
                p(-1., 2., -1.),
            ],
            white,
        ),
        (
            [
                p(-1., 0., 1.),
                p(-1., 0., -1.),
                p(-1., 2., -1.),
                p(-1., 2., 1.),
            ],
            red,
        ),
        (
            [p(1., 0., -1.), p(1., 0., 1.), p(1., 2., 1.), p(1., 2., -1.)],
            green,
        ),
    ];
    let draws = walls
        .into_iter()
        .map(|(corners, paint)| Draw::new(quad(renderer, corners), paint))
        .collect();
    Cornell {
        draws,
        camera: Camera::look_at(
            Vec3::new(0.0, 1.0, 3.4),
            Vec3::new(0.0, 0.9, 0.0),
            Vec3::Y,
            0.8,
            1.0,
            0.05,
        ),
    }
}

fn lit_box(scene: &Cornell, look: Look) -> Frame {
    let mut frame = framed(scene.camera, look, &scene.draws);
    frame.ambient(Vec3::ZERO);
    frame.light(Light::point(Vec3::new(0.0, 1.85, 0.0), 6.0).intensity(6.0));
    frame
}

fn bounce_look(tier: Tier) -> Look {
    let mut look = quiet();
    look.illumination.tier = tier;
    look.illumination.strength = 1.0;
    look
}

#[test]
fn illumination_bleeds_the_red_wall_into_the_corner() {
    for tier in [Tier::RayTraced, Tier::ScreenSpace] {
        let mut renderer = traced_renderer();
        let scene = cornell(&mut renderer);
        let mut shots = Shots::new(&mut renderer);
        let corner = pixel_of(&scene.camera, Vec3::new(-0.85, 0.0, 0.0));
        let plain = rgb(
            &shots.settle(&mut renderer, &lit_box(&scene, bounce_look(Tier::Off)), 2),
            corner,
        );
        let bounced = rgb(
            &shots.settle(&mut renderer, &lit_box(&scene, bounce_look(tier)), 24),
            corner,
        );
        let gained = bounced - plain;
        assert!(
            gained.x > 4.0 && gained.x > gained.y + 2.0 && gained.x > gained.z + 2.0,
            "{tier:?}: the floor beside the red wall went from {plain} to {bounced}"
        );
    }
}

fn every_tier(tier: Tier) -> Look {
    let mut look = quiet();
    look.shadows.tier = tier;
    look.occlusion.tier = tier;
    look.occlusion.strength = 1.0;
    look.reflections.tier = tier;
    look.reflections.strength = 1.0;
    look.illumination.tier = tier;
    look.illumination.strength = 1.0;
    look
}

#[test]
fn auto_tiers_fall_back_to_screen_space_without_ray_tracing() {
    let mut renderer = raster_renderer();
    let scene = cornell(&mut renderer);
    let mut shots = Shots::new(&mut renderer);
    let auto = shots.settle(&mut renderer, &lit_box(&scene, every_tier(Tier::Auto)), 3);
    let mut shots = Shots::new(&mut renderer);
    let screen = shots.settle(
        &mut renderer,
        &lit_box(&scene, every_tier(Tier::ScreenSpace)),
        3,
    );
    assert!(auto == screen, "Auto draws what ScreenSpace draws");
}

#[test]
fn ray_traced_tiers_fail_without_ray_tracing() {
    let mut renderer = raster_renderer();
    let scene = cornell(&mut renderer);
    let mut shots = Shots::new(&mut renderer);
    type Demand = fn(&mut Look);
    let demands: [(&str, Demand); 4] = [
        ("shadows", |look| look.shadows.tier = Tier::RayTraced),
        ("occlusion", |look| look.occlusion.tier = Tier::RayTraced),
        ("reflections", |look| {
            look.reflections.tier = Tier::RayTraced
        }),
        ("illumination", |look| {
            look.illumination.tier = Tier::RayTraced
        }),
    ];
    for (effect, demand) in demands {
        let mut look = every_tier(Tier::ScreenSpace);
        demand(&mut look);
        let refused = shots.render(&mut renderer, &lit_box(&scene, look));
        assert!(
            matches!(
                refused,
                Err(Error::Gpu(rikka_renderer::Error::NotEnabled(
                    Capability::RayTracing
                )))
            ),
            "ray traced {effect} on a raster device gave {refused:?}"
        );
    }
}

fn traced_box(renderer: &mut Renderer, scene: &Cornell) -> Frame {
    let blocker = quad(
        renderer,
        [
            Vec3::new(-0.3, 1.2, 0.3),
            Vec3::new(0.3, 1.2, 0.3),
            Vec3::new(0.3, 1.2, -0.3),
            Vec3::new(-0.3, 1.2, -0.3),
        ],
    );
    let grey = material(renderer, Vec3::splat(0.6));
    let mut look = bounce_look(Tier::RayTraced);
    look.shadows.tier = Tier::RayTraced;
    let mut frame = framed(scene.camera, look, &scene.draws);
    frame
        .ambient(Vec3::ZERO)
        .light(
            Light::point(Vec3::new(0.0, 1.85, 0.0), 6.0)
                .source_size(0.05)
                .intensity(6.0)
                .shadow(ShadowQuality::High),
        )
        .draw(Draw::new(blocker, grey));
    frame
}

#[test]
fn camera_cut_drops_traced_histories() {
    let mut renderer = traced_renderer();
    let scene = cornell(&mut renderer);
    let lit = traced_box(&mut renderer, &scene);
    let mut look = bounce_look(Tier::RayTraced);
    look.shadows.tier = Tier::RayTraced;
    let mut dark = framed(scene.camera, look, &scene.draws);
    dark.ambient(Vec3::ZERO).time(2.0);
    for antialiasing in [Antialiasing::Multisample, Antialiasing::Temporal] {
        let mut shots = Shots::antialiased(&mut renderer, antialiasing);
        shots.settle(&mut renderer, &lit, 32);
        dark.cut();
        let after = shots.read(&mut renderer, &dark);
        let brightest = (0..(SIZE * SIZE) as usize)
            .map(|at| brightness(&after, at))
            .fold(0.0, f32::max);
        assert!(
            brightest < BACKGROUND,
            "{antialiasing:?}: the unlit box still glows at {brightest} after a cut"
        );
    }
}

fn glowing(renderer: &mut Renderer, luminance: f32) -> MaterialId {
    let desc = rikka_test_renderer_3d::standard(
        Vec4::new(0.0, 0.0, 0.0, 1.0),
        MaterialState::opaque().double_sided(),
    )
    .with("emission_color", Vec3::ONE)
    .and_then(|desc| desc.with("emission_luminance", luminance * NITS_PER_RADIANCE_UNIT))
    .and_then(|desc| desc.with("specular_roughness", 0.9))
    .expect("an emission");
    renderer
        .three()
        .create_material(desc)
        .expect("a glowing material")
}

fn resampled_look(resampling: Resampling) -> Look {
    let mut look = bounce_look(Tier::RayTraced);
    look.illumination.resampling = resampling;
    rikka_test_renderer_3d::exposure_mut(&mut look).adaptation = 0.0;
    look
}

fn raw_bounces(resampling: Resampling) -> Look {
    let mut look = resampled_look(resampling);
    look.denoise = Denoise {
        history: 1.0,
        passes: 0,
    };
    look
}

#[test]
fn resampling_lowers_the_noise_of_raw_traced_bounces() {
    const WARMING: usize = 16;
    const MEASURED: usize = 16;
    const REFERENCE: usize = 128;
    let mut renderer = traced_renderer();
    let mut scene = cornell(&mut renderer);
    let patch = quad(
        &mut renderer,
        [
            Vec3::new(-0.4, 1.98, -0.4),
            Vec3::new(0.4, 1.98, -0.4),
            Vec3::new(0.4, 1.98, 0.4),
            Vec3::new(-0.4, 1.98, 0.4),
        ],
    );
    let glow = glowing(&mut renderer, 2.0);
    scene.draws.push(Draw::new(patch, glow));
    let frame = |resampling| {
        let mut frame = framed(scene.camera, raw_bounces(resampling), &scene.draws);
        frame.ambient(Vec3::ZERO);
        frame
    };
    let ceiling = pixel_of(&scene.camera, Vec3::new(0.0, 1.98, 0.0)).1;
    let size = SIZE as usize;
    let rows = match ceiling < size / 2 {
        true => size / 2 + 8..size - 8,
        false => 8..size / 2 - 8,
    };
    let region: Vec<usize> = rows
        .flat_map(|y| (16..size - 16).map(move |x| y * size + x))
        .collect();
    let measure = |shots: &mut Shots, renderer: &mut Renderer, frame: &Frame| {
        let mut frames = Vec::with_capacity(MEASURED);
        shots.settle(renderer, frame, WARMING);
        for _ in 0..MEASURED {
            let pixels = shots.read(renderer, frame);
            frames.push(
                region
                    .iter()
                    .map(|&at| linear_brightness(&pixels, at))
                    .collect::<Vec<f32>>(),
            );
        }
        frames
    };
    let plain_frame = frame(Resampling::Off);
    let mut plain = Shots::new(&mut renderer);
    let plain_frames = measure(&mut plain, &mut renderer, &plain_frame);
    let mut reference = vec![0.0; region.len()];
    for _ in 0..REFERENCE {
        let pixels = plain.read(&mut renderer, &plain_frame);
        for (sum, &at) in reference.iter_mut().zip(&region) {
            *sum += linear_brightness(&pixels, at) / REFERENCE as f32;
        }
    }
    let error = |frames: &[Vec<f32>]| {
        frames
            .iter()
            .flat_map(|levels| {
                levels
                    .iter()
                    .zip(&reference)
                    .map(|(a, b)| (a - b) * (a - b))
            })
            .sum::<f32>()
            / (frames.len() * reference.len()) as f32
    };
    let mut resampled = Shots::new(&mut renderer);
    let resampled_frames = measure(
        &mut resampled,
        &mut renderer,
        &frame(Resampling::Spatiotemporal),
    );
    let mean = reference.iter().sum::<f32>() / reference.len() as f32;
    let resampled_mean = resampled_frames.iter().flatten().sum::<f32>()
        / (resampled_frames.len() * reference.len()) as f32;
    let plain_error = error(&plain_frames);
    let resampled_error = error(&resampled_frames);
    assert!(
        mean > 4.0 && resampled_error < 0.15 * plain_error,
        "the room lit by a glowing patch (mean level {mean}) has a squared error of \
         {resampled_error} with resampling against {plain_error} without"
    );
    assert!(
        (resampled_mean - mean).abs() < 0.25 * mean,
        "resampling keeps the bounced energy: {resampled_mean} against {mean}"
    );
}
