use rikka_renderer::Renderer;
use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::{Mat4, Vec2, Vec3, Vec4};
use rikka_renderer_3d::{
    Builds, Draw, Frame, Light, MaterialDesc, MaterialPass, MaterialState, ShaderCompiler,
    ShadowQuality, ToneMapping,
};

use crate::support::{SIZE, ambient_frame, flat, quad, read, renderer, viewport};

const IRRADIANCE: &str = r#"
import rikka;

struct Surface : ISurface<RikkaNoData> {
    [Default(1.0)] float gain;

    [constref]
    RikkaSurfaceData<RikkaNoData> evaluate(RikkaPixel pixel, RikkaContext context) {
        RikkaNoData data;
        data.unused = 0u;
        return rikka_surface_data(pixel, data);
    }
};

struct Model : IShadingModel {
    typealias Data = RikkaNoData;
    typealias State = float4;

    [constref]
    State prepare(RikkaPixel pixel, RikkaSurfaceData<Data> surface, RikkaContext context) {
        return float4(normalize(surface.normal), 0.0);
    }

    [constref]
    void direct(inout State state, RikkaLightSample light, inout RikkaShadowQuery shadow, RikkaContext context) {
        state.w += light.irradiance(context.frame, state.xyz) * light.light.intensity;
    }

    [constref]
    void indirect(inout State state, RikkaIndirect indirect, RikkaContext context) {
    }

    [constref]
    float4 resolve(State state, RikkaPixel pixel, RikkaContext context) {
        return float4(float3(state.w), 1.0);
    }
};
"#;

const SHADOW_MAP: &str = r#"
import rikka;

struct Surface : ISurface<RikkaNoData> {
    [Default(1.0)] float gain;

    [constref]
    RikkaSurfaceData<RikkaNoData> evaluate(RikkaPixel pixel, RikkaContext context) {
        RikkaNoData data;
        data.unused = 0u;
        return rikka_surface_data(pixel, data);
    }
};

struct Model : IShadingModel {
    typealias Data = RikkaNoData;
    typealias State = float;

    [constref]
    State prepare(RikkaPixel pixel, RikkaSurfaceData<Data> surface, RikkaContext context) {
        return 1.0;
    }

    [constref]
    void direct(inout State state, RikkaLightSample light, inout RikkaShadowQuery shadow, RikkaContext context) {
        state *= shadow.map();
    }

    [constref]
    void indirect(inout State state, RikkaIndirect indirect, RikkaContext context) {
    }

    [constref]
    float4 resolve(State state, RikkaPixel pixel, RikkaContext context) {
        return float4(float3(state), 1.0);
    }
};
"#;

const EYE: Vec3 = Vec3::new(0.0, 0.0, 3.0);
const FOV: f32 = 1.0;

fn screen(point: Vec3) -> (usize, usize) {
    let focal = 1.0 / (0.5 * FOV).tan();
    let depth = EYE.z - point.z;
    let ndc = Vec2::new(point.x, point.y) * focal / depth;
    let x = (ndc.x * 0.5 + 0.5) * SIZE as f32;
    let y = (0.5 - ndc.y * 0.5) * SIZE as f32;
    (x as usize, y as usize)
}

fn texel(pixels: &[u8], (x, y): (usize, usize)) -> [u8; 4] {
    let i = (y * SIZE as usize + x) * 4;
    [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
}

fn luminance(pixels: &[u8], at: (usize, usize)) -> f32 {
    let [r, g, b, _] = texel(pixels, at);
    0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
}

fn linear(encoded: u8) -> f32 {
    let value = f32::from(encoded) / 255.0;
    match value <= 0.04045 {
        true => value / 12.92,
        false => ((value + 0.055) / 1.055).powf(2.4),
    }
}

fn lit_frame() -> Frame {
    let mut frame = ambient_frame(0.0);
    frame.tone_mapping(ToneMapping::Clamp);
    frame
}

fn form_factor_corner(x: f32, y: f32) -> f32 {
    let a = (1.0 + x * x).sqrt();
    let b = (1.0 + y * y).sqrt();
    (x / a * (y / a).atan() + y / b * (x / b).atan()) / (2.0 * std::f32::consts::PI)
}

#[test]
fn area_light_irradiance_matches_the_analytic_integral() {
    let mut renderer = renderer();
    let mut view = viewport(&mut renderer, 1);
    let receiver = quad(&mut renderer, 0.0, 1.0);
    let template = ShaderCompiler::with_builds(Builds::Drafts)
        .and_then(|compiler| compiler.template("irradiance", IRRADIANCE))
        .expect("the irradiance template compiles");
    let material = renderer
        .three()
        .create_material(MaterialDesc::new(&template))
        .expect("a material");
    let pi = std::f32::consts::PI;
    let luminance = 0.4;
    let toward = Vec3::NEG_Z;
    let cases = [
        (
            "rect",
            Light::rect(Vec3::new(0.0, 0.0, 0.5), toward, Vec3::X, 1.0, 0.6, 50.0),
            pi * 4.0 * form_factor_corner(1.0, 0.6),
        ),
        (
            "disc",
            Light::disc(Vec3::new(0.0, 0.0, 0.5), toward, 0.4, 50.0),
            pi * 0.16 / (0.25 + 0.16),
        ),
        (
            "sphere",
            Light::sphere(Vec3::new(0.0, 0.0, 0.6), 0.15, 50.0),
            pi * 0.15 * 0.15 / 0.36,
        ),
    ];
    for (name, light, form) in cases {
        let mut frame = lit_frame();
        frame
            .light(light.intensity(luminance))
            .draw(Draw::new(receiver, material));
        let pixels = read(&mut renderer, &mut view, &frame);
        let measured = linear(texel(&pixels, (64, 64))[0]);
        let expected = luminance * form;
        let error = (measured - expected).abs() / expected;
        assert!(
            error < 0.05,
            "{name}: irradiance {measured} against the analytic {expected}"
        );
    }
}

#[test]
fn shadow_map_holds_every_caster_but_transparent_ones_that_write_no_depth() {
    let mut renderer = renderer();
    let mut view = viewport(&mut renderer, 1);
    let floor = quad(&mut renderer, 0.0, 1.5);
    let pane = quad(&mut renderer, 0.0, 0.3);
    let template = ShaderCompiler::with_builds(Builds::Drafts)
        .and_then(|compiler| compiler.template("shadow_map", SHADOW_MAP))
        .expect("the shadow map template compiles");
    let receiver = renderer
        .three()
        .create_material(MaterialDesc::new(&template))
        .expect("a receiver");
    let passes = [
        (MaterialPass::Opaque, MaterialState::opaque()),
        (MaterialPass::Masked, MaterialState::masked()),
        (MaterialPass::Transparent, MaterialState::transparent()),
    ];
    for (pass, state) in passes {
        for depth_write in [false, true] {
            let caster = renderer
                .three()
                .create_material(rikka_test_renderer_3d::standard(
                    Vec4::ONE,
                    state.depth(true, depth_write).shadows(true, true),
                ))
                .expect("a caster");
            let mut frame = lit_frame();
            frame
                .light(
                    Light::directional(Vec3::new(1.0, 0.0, -1.0))
                        .intensity(2.0)
                        .shadow(ShadowQuality::High),
                )
                .draw(Draw::new(floor, receiver))
                .draw(
                    Draw::new(pane, caster)
                        .transform(Mat4::from_translation(Vec3::new(-0.5, 0.0, 0.5))),
                );
            let pixels = read(&mut renderer, &mut view, &frame);
            let lit = luminance(&pixels, screen(Vec3::new(0.9, 0.0, 0.0)));
            let under = luminance(&pixels, screen(Vec3::new(0.1, 0.0, 0.0)));
            let case = format!("{pass:?} caster, depth write {depth_write}");
            assert!(lit > 200.0, "{case}: the open floor sees the light: {lit}");
            match pass == MaterialPass::Transparent && !depth_write {
                true => assert!(
                    under > 0.9 * lit,
                    "{case} only tints, so the map passes the light: {under} of {lit}"
                ),
                false => assert!(
                    under < 0.05 * lit,
                    "{case} occludes like a solid: {under} of {lit}"
                ),
            }
        }
    }
}

#[test]
fn cached_local_shadows_follow_moved_casters() {
    let mut renderer = renderer();
    let mut view = viewport(&mut renderer, 1);
    let floor = quad(&mut renderer, 0.0, 1.5);
    let blocker = quad(&mut renderer, 0.0, 0.15);
    let white = flat(&mut renderer, [1.0, 1.0, 1.0, 1.0]);
    let draw = |at: Vec3, renderer: &mut Renderer, view: &mut rikka_renderer_3d::Viewport| {
        let mut frame = lit_frame();
        frame
            .light(
                Light::spot(Vec3::new(0.0, 0.0, 1.2), Vec3::NEG_Z, 4.0, 0.6, 0.9)
                    .intensity(3.0)
                    .shadow(ShadowQuality::Medium),
            )
            .draw(Draw::new(floor, white))
            .draw(Draw::new(blocker, white).transform(Mat4::from_translation(at)));
        read(renderer, view, &frame)
    };
    let left = Vec3::new(-0.3, 0.0, 0.6);
    let right = Vec3::new(0.3, 0.0, 0.6);
    let first = draw(left, &mut renderer, &mut view);
    let again = draw(left, &mut renderer, &mut view);
    assert_eq!(
        first, again,
        "an unchanged light and caster redraw the same shadow"
    );
    let moved = draw(right, &mut renderer, &mut view);
    let under = |pixels: &[u8], x: f32| luminance(pixels, screen(Vec3::new(x * 2.0, 0.0, 0.0)));
    assert!(
        under(&first, -0.35) < 0.3 * under(&moved, -0.35),
        "the shadow left where the caster was: {} vs {}",
        under(&first, -0.35),
        under(&moved, -0.35)
    );
    assert!(
        under(&moved, 0.35) < 0.3 * under(&first, 0.35),
        "and fell where it went: {} vs {}",
        under(&moved, 0.35),
        under(&first, 0.35)
    );
}
