use std::time::{Duration, Instant};

use rikka_renderer::Renderer;
use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{BuiltinTemplate, MaterialDesc, MaterialTemplate, Value};
use rikka_shader_graph::{Arg, Builder, Graph, GraphKind, Library, NodeKind};

use crate::checks::{built, encoded, near};
use crate::support::{SIZE, compiled, lit, material, pixels, renderer, rgb, sphere, sphere_of};

const LIGHT: Vec3 = Vec3::new(-1.0, -0.3, -1.0);

const BUILD_LIMIT: Duration = Duration::from_secs(60);

const LAYERS: usize = 4;

const RESIDENT_LIMIT: u64 = 6 << 30;

fn closure<const N: usize>(
    renderer: &mut Renderer,
    id: &str,
    inputs: [(&str, Arg); N],
    light: Vec3,
) -> Vec<u8> {
    let library = Library::standard();
    let mut builder = Builder::new(GraphKind::Material, &library);
    let node = builder.external(id, inputs);
    let shader = builder.out(node, "shader");
    builder.output([("surface", shader.into())]);
    let graph = builder.finish().expect("a valid graph");
    let graphed = compiled(&graph, &library);
    let drawn = material(renderer, MaterialDesc::new(graphed.template()));
    sphere_of(renderer, &[drawn], light)
}

fn standard(renderer: &mut Renderer, values: &[(&str, Value)]) -> Vec<u8> {
    let template = MaterialTemplate::builtin(BuiltinTemplate::Standard);
    let desc = values
        .iter()
        .try_fold(MaterialDesc::new(&template), |desc, (name, value)| {
            desc.with(name, value.clone())
        })
        .expect("standard parameters");
    let drawn = material(renderer, desc);
    sphere_of(renderer, &[drawn], LIGHT)
}

fn alike(a: &[u8], b: &[u8], tolerance: i32) -> Option<(u32, u32)> {
    (0..SIZE * SIZE)
        .map(|at| (at % SIZE, at / SIZE))
        .find(|(x, y)| !near(rgb(a, *x, *y), rgb(b, *x, *y), tolerance))
}

struct Counterpart<'a> {
    closure: &'a str,
    inputs: [(&'a str, Arg); 2],
    standard: &'a [(&'a str, Value)],
}

#[test]
fn diffuse_and_glossy_match_the_standard_template() {
    let mut renderer = renderer();
    let counterparts = [
        Counterpart {
            closure: "bsdf.diffuse",
            inputs: [("color", [0.7, 0.4, 0.2].into()), ("roughness", 0.5.into())],
            standard: &[
                ("base_color", Value::Vec3(Vec3::new(0.7, 0.4, 0.2))),
                ("base_diffuse_roughness", Value::Float(0.5)),
                ("specular_weight", Value::Float(0.0)),
            ],
        },
        Counterpart {
            closure: "bsdf.glossy",
            inputs: [("color", [1.0, 1.0, 1.0].into()), ("roughness", 0.4.into())],
            standard: &[
                ("base_color", Value::Vec3(Vec3::ONE)),
                ("base_metalness", Value::Float(1.0)),
                ("specular_roughness", Value::Float(0.4)),
            ],
        },
    ];
    for counterpart in counterparts {
        let id = counterpart.closure;
        let found = closure(&mut renderer, id, counterpart.inputs, LIGHT);
        let reference = standard(&mut renderer, counterpart.standard);
        assert!(
            rgb(&found, SIZE / 2, SIZE / 2) != [0, 0, 0],
            "{id} draws something"
        );
        if let Some((x, y)) = alike(&found, &reference, 3) {
            panic!(
                "{id} differs from its reference at {x},{y}: {:?} against {:?}",
                rgb(&found, x, y),
                rgb(&reference, x, y)
            );
        }
    }
}

#[test]
fn toon_closure_is_flat_within_its_size_and_normalized_like_cycles() {
    let mut renderer = renderer();
    let size: f32 = 0.2;
    let shot = closure(
        &mut renderer,
        "bsdf.toon",
        [
            ("color", [0.5, 0.5, 0.5].into()),
            ("size", size.into()),
            ("smooth", 0.0.into()),
        ],
        Vec3::NEG_Z,
    );
    let edge = size * std::f32::consts::FRAC_PI_2;
    let normalized = 1.0 / (std::f32::consts::TAU * (1.0 - edge.cos()));
    let ambient = 0.2;
    let lit = encoded(0.5 * (2.0 * normalized + ambient));
    let unlit = encoded(0.5 * ambient);
    assert!(
        near(rgb(&shot, SIZE / 2, SIZE / 2), [lit; 3], 2),
        "the centre faces the light: {:?} against {lit}",
        rgb(&shot, SIZE / 2, SIZE / 2)
    );
    assert!(
        near(rgb(&shot, SIZE / 2 + 12, SIZE / 2), [unlit; 3], 2),
        "35° off the light is outside a 18° toon size: {:?} against {unlit}",
        rgb(&shot, SIZE / 2 + 12, SIZE / 2)
    );
}

fn layered(library: &Library, count: usize) -> Graph {
    let mut builder = Builder::new(GraphKind::Material, library);
    let mut shaders: Vec<Arg> = (0..count)
        .map(|_| {
            let node = builder.external(
                "bsdf.principled",
                [
                    ("base_color", [0.8, 0.45, 0.3].into()),
                    ("roughness", 0.4.into()),
                    ("coat_weight", 0.3.into()),
                ],
            );
            builder.out(node, "shader").into()
        })
        .collect();
    while shaders.len() > 1 {
        let pairs: Vec<Arg> = shaders
            .chunks(2)
            .map(|pair| match pair {
                [a, b] => builder
                    .shader(
                        NodeKind::MixShader,
                        [("a", a.clone()), ("b", b.clone()), ("factor", 0.5.into())],
                    )
                    .into(),
                [single] => single.clone(),
                _ => unreachable!("chunks of two"),
            })
            .collect();
        shaders = pairs;
    }
    builder.output([("surface", shaders.remove(0))]);
    builder.finish().expect("a valid graph")
}

fn peak_resident() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("procfs");
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|rest| {
            rest.trim()
                .trim_end_matches("kB")
                .trim()
                .parse::<u64>()
                .ok()
        })
        .expect("VmHWM in kB")
        * 1024
}

#[test]
fn even_mixes_of_principled_closures_build_quickly_and_draw_like_the_standard_template() {
    let mut renderer = renderer();
    let library = Library::standard();
    let start = Instant::now();
    let graphed = compiled(&layered(&library, LAYERS), &library);
    let template = graphed.template();
    let drawn = material(&mut renderer, MaterialDesc::new(template));
    let mesh = sphere(&mut renderer);
    let frame = lit(mesh, &[drawn], LIGHT);
    let drafted = pixels(&mut renderer, &frame);
    let draft = template.generation();
    let optimized = built(&mut renderer, &frame, template);
    let took = start.elapsed();
    assert!(
        template.generation() > draft,
        "the optimized build replaces the draft"
    );
    println!(
        "{LAYERS} × bsdf.principled: built in {took:?}, peak resident {} MiB",
        peak_resident() >> 20
    );
    assert!(took < BUILD_LIMIT, "{LAYERS} layers took {took:?} to build");
    assert!(
        peak_resident() < RESIDENT_LIMIT,
        "building layered closures peaked at {} MiB",
        peak_resident() >> 20
    );
    let one = standard(
        &mut renderer,
        &[
            ("base_color", Value::Vec3(Vec3::new(0.8, 0.45, 0.3))),
            ("specular_roughness", Value::Float(0.4)),
            ("coat_weight", Value::Float(0.3)),
        ],
    );
    assert!(rgb(&one, SIZE / 2, SIZE / 2) != [0, 0, 0]);
    for (build, mixed) in [("draft", drafted), ("optimized build", optimized)] {
        if let Some((x, y)) = alike(&mixed, &one, 2) {
            panic!(
                "the {build} of {LAYERS} even layers differs from one at {x},{y}: {:?} against {:?}",
                rgb(&mixed, x, y),
                rgb(&one, x, y)
            );
        }
    }
}
