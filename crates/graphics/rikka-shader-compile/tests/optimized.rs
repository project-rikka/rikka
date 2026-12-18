use std::sync::OnceLock;
use std::time::{Duration, Instant};

use rikka_renderer::Renderer;
use rikka_renderer_3d::Three;
use rikka_renderer_3d::{Frame, MaterialDesc, MaterialTemplate, ShaderCompiler, TemplateReadiness};
use rikka_shader_compile::Material;
use rikka_shader_graph::{Builder, Graph, GraphKind, Library};

use crate::support::{
    LAYERS, LIGHT, SIZE, alike, compile, layered, lit, material, one_layer, pixels, renderer, rgb,
    sphere, standard,
};

const BUILD_LIMIT: Duration = Duration::from_secs(60);

const RESIDENT_LIMIT: u64 = 6 << 30;

fn optimizing(graph: &Graph, library: &Library) -> Material {
    static COMPILER: OnceLock<ShaderCompiler> = OnceLock::new();
    let compiler = COMPILER.get_or_init(|| ShaderCompiler::new().expect("libslang loads"));
    compile(graph, library, compiler)
}

fn built(renderer: &mut Renderer, frame: &Frame, template: &MaterialTemplate) -> Vec<u8> {
    rikka_test_renderer_3d::built(template, || pixels(renderer, frame))
}

fn drawable(template: &MaterialTemplate) -> bool {
    matches!(template.readiness(), TemplateReadiness::Drawable)
}

fn close(a: &[u8], b: &[u8], tolerance: i32) -> bool {
    a.iter()
        .zip(b)
        .all(|(a, b)| (i32::from(*a) - i32::from(*b)).abs() <= tolerance)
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
fn even_mixes_of_principled_closures_optimize_within_budget_and_draw_like_the_standard_template() {
    let mut renderer = renderer();
    let library = Library::standard();
    let start = Instant::now();
    let graphed = optimizing(&layered(&library), &library);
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
    let one = standard(&mut renderer, &one_layer());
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

#[test]
fn subsurface_routing_optimizes_the_scatter_variant_when_it_appears() {
    let mut renderer = renderer();
    let library = Library::standard();
    let mut builder = Builder::new(GraphKind::Material, &library);
    let surface = builder.external(
        "bsdf.principled",
        [
            ("base_color", [0.8, 0.5, 0.4].into()),
            ("subsurface_weight", 1.0.into()),
        ],
    );
    let shader = builder.out(surface, "shader");
    builder.output([("surface", shader.into())]);
    let graph = builder.finish().expect("a valid graph");
    let graphed = optimizing(&graph, &library);
    let weight = graphed
        .sockets()
        .iter()
        .find(|socket| socket.at.port == "subsurface_weight")
        .map(|socket| socket.name.clone())
        .expect("the set weight is a socket");
    let template = graphed.template();
    let skin = material(
        &mut renderer,
        MaterialDesc::new(template)
            .with(&weight, 0.0)
            .expect("the weight is a parameter"),
    );
    let mesh = sphere(&mut renderer);
    let mut frame = lit(mesh, &[skin], LIGHT);
    frame.look(rikka_test_renderer_3d::minimal_look());
    built(&mut renderer, &frame, template);

    renderer
        .three()
        .set_material(skin, &weight, 1.0)
        .expect("the weight takes the value");
    let scattered = pixels(&mut renderer, &frame);
    assert!(
        drawable(template),
        "the scatter variant waits for its optimized build"
    );
    let optimized = built(&mut renderer, &frame, template);
    assert!(rgb(&scattered, SIZE / 2, SIZE / 2) != [0, 0, 0]);
    assert!(
        close(&scattered, &optimized, 2),
        "both builds scatter alike"
    );
}
