use rikka_shader_graph::{
    Arg, Builder, DirectionSpace, Function, FunctionPort, GraphKind, Input, Library, NodeKind,
    Noise, ParameterDecl, PositionSpace, Problem, ValueType, ViewSpace, Wire,
};
use rikka_slang::TextureKind;

fn problems(result: Result<rikka_shader_graph::Graph, rikka_shader_graph::Error>) -> Vec<Problem> {
    match result {
        Ok(_) => Vec::new(),
        Err(error) => error
            .errors()
            .iter()
            .map(|error| error.problem.clone())
            .collect(),
    }
}

#[test]
fn per_light_values_only_feed_a_lighting_node() {
    let library = Library::standard();
    let mut builder = Builder::new(GraphKind::Material, &library);
    let color = builder.input(Input::LightColor);
    let glow = builder.shader(NodeKind::Emission, [("color", color.into())]);
    builder.output([("surface", glow.into())]);
    assert_eq!(problems(builder.finish()), [Problem::PerLight]);
}

#[test]
fn light_and_surroundings_do_not_combine() {
    let library = Library::standard();
    let mut builder = Builder::new(GraphKind::Material, &library);
    let color = builder.input(Input::LightColor);
    let ambient = builder.input(Input::Ambient);
    let both = builder.add(color, ambient);
    let shader = builder.shader(NodeKind::Lighting, [("light", both.into())]);
    builder.output([("surface", shader.into())]);
    assert!(problems(builder.finish()).contains(&Problem::MixedLighting));
}

#[test]
fn set_sockets_become_uniforms_with_their_value_as_default() {
    let library = Library::standard();
    let mut builder = Builder::new(GraphKind::Material, &library);
    let glow = builder.shader(NodeKind::Emission, [("color", [1.0, 0.5, 0.0].into())]);
    builder.output([("surface", glow.into())]);
    let graph = builder.finish().expect("a valid graph");
    let material = graph.material(&library, "glow").expect("it compiles");

    assert_eq!(material.sockets.len(), 1);
    assert_eq!(material.sockets[0].ty, ValueType::Float3);
    let declared = format!(
        "[Default(1.0, 0.5, 0.0)] [Hint(\"hidden\")] float3 {};",
        material.sockets[0].name
    );
    assert!(material.source.contains(&declared), "{}", material.source);
    assert!(
        !material.source.contains("strength"),
        "the unset strength folds away"
    );
}

#[test]
fn cutouts_keep_the_opacity_factors_the_uv_alone_decides() {
    let library = Library::standard();
    let coverage = |alpha: fn(&mut Builder<'_>, Wire, Wire) -> Wire| {
        let mut builder = Builder::new(GraphKind::Material, &library);
        let uv = builder.input(Input::Uv);
        let across = builder.swizzle(uv, "x");
        let second = builder.input(Input::SecondUv);
        let unseen = builder.swizzle(second, "x");
        let alpha = alpha(&mut builder, across, unseen);
        let glow = builder.shader(NodeKind::Emission, []);
        builder.output([("surface", glow.into()), ("alpha", alpha.into())]);
        let graph = builder.finish().expect("a valid graph");
        let source = graph.material(&library, "cut").expect("it compiles").source;
        let (_, body) = source.split_once("override float coverage")?;
        Some(body.split_once("\n    }")?.0.to_owned())
    };
    let cut = coverage(|b, across, unseen| {
        let product = b.multiply(across, unseen);
        b.lerp(1.0, product, 0.5)
    })
    .expect("the uv decides one factor");
    assert!(cut.contains("coverage.uv"), "{cut}");
    assert!(!cut.contains("second_uv"), "{cut}");

    let turned = coverage(|b, across, unseen| {
        let product = b.multiply(across, unseen);
        b.subtract(1.0, product)
    });
    assert_eq!(turned, None, "a dropped factor would cut too much");
    assert_eq!(coverage(|_, _, unseen| unseen), None);
}

#[test]
fn functions_inline_per_call_into_one_loop_over_the_model() {
    let library = Library::standard();
    let mut builder = Builder::new(GraphKind::Material, &library);
    builder.function(
        "tinted",
        Function {
            inputs: vec![FunctionPort::new("tint", ValueType::Float3)],
            outputs: vec![FunctionPort::new("shader", ValueType::Shader)],
            ..Function::default()
        },
        |builder| {
            let tint = builder.function_input("tint");
            let lit = builder.external("bsdf.standard", [("base_color", tint.into())]);
            let lit = builder.out(lit, "shader");
            builder.function_output("shader", lit);
        },
    );
    let warm = builder.call("tinted", [("tint", [1.0, 0.5, 0.2].into())]);
    let cool = builder.call("tinted", [("tint", [0.2, 0.5, 1.0].into())]);
    let (warm, cool) = (builder.out(warm, "shader"), builder.out(cool, "shader"));
    let mixed = builder.shader(
        NodeKind::MixShader,
        [
            ("a", warm.into()),
            ("b", cool.into()),
            ("factor", 0.25.into()),
        ],
    );
    builder.output([("surface", mixed.into())]);
    let graph = builder.finish().expect("a valid graph");
    let source = graph
        .material(&library, "mixed")
        .expect("it compiles")
        .source;
    assert_eq!(
        source
            .matches("rikka_closure_lit<RikkaStandardModel>")
            .count(),
        1,
        "both calls share one instance of the model's code\n{source}"
    );
    assert!(source.contains("_shade[2];"), "{source}");
    assert!(!source.contains("rikka_illuminate(this"), "{source}");
}

fn fbm(builder: &mut Builder<'_>, scale: f32) -> Wire {
    let position = builder.input(Input::Position(PositionSpace::World));
    let scaled = builder.multiply(position, Arg::from(scale));
    let node = builder.with(
        NodeKind::Fbm(Noise::Gradient),
        [("position", scaled.into())],
    );
    builder.out(node, "value")
}

fn line<'s>(source: &'s str, needle: &str) -> &'s str {
    source
        .lines()
        .find(|line| line.contains(needle))
        .unwrap_or_else(|| panic!("no line holds {needle}\n{source}"))
}

fn depth(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

#[test]
fn gates_wrap_only_the_branch_their_operand_owns() {
    let library = Library::standard();
    let mut builder = Builder::new(GraphKind::Material, &library);
    let shared = fbm(&mut builder, 3.0);
    let private = fbm(&mut builder, 5.0);
    let detail = builder.multiply(&private, &shared);
    let mix = builder.parameter(ParameterDecl::float("mix", 0.0));
    let base = builder.lerp([0.2, 0.3, 0.8], detail, mix);
    let glow = builder.add(base, &shared);
    let shader = builder.shader(NodeKind::Emission, [("color", glow.into())]);
    builder.output([("surface", shader.into())]);
    let source = builder
        .finish()
        .expect("a valid graph")
        .material(&library, "gated")
        .expect("it generates")
        .source;

    assert!(
        line(&source, " mix;").starts_with("    [Feature(7)]"),
        "{source}"
    );
    let gate = line(&source, "if (rikka_feature(7u))");
    let owned = line(&source, &format!("_{} = rikka_graph_fbm", private.node()));
    let kept = line(&source, &format!("_{} = rikka_graph_fbm", shared.node()));
    assert_eq!(depth(owned), depth(gate) + 4, "{source}");
    assert_eq!(depth(kept), depth(gate), "{source}");
}

#[test]
fn varying_gates_keep_derivative_reads_outside_their_branch() {
    let library = Library::standard();
    let mut builder = Builder::new(GraphKind::Material, &library);
    let map = builder.parameter(ParameterDecl::texture("map", TextureKind::Colour));
    let uv = builder.input(Input::Uv);
    let read = builder.texture(
        TextureKind::Colour,
        [("texture", map.into()), ("uv", uv.into())],
    );
    let read = builder.out(read, "rgb");
    let mut grain = fbm(&mut builder, 1.0);
    for octave in 2..10 {
        let finer = fbm(&mut builder, octave as f32);
        grain = builder.multiply(grain, finer);
    }
    let detail = builder.multiply(read, grain);
    let normal = builder.input(Input::Normal(DirectionSpace::World));
    let view = builder.input(Input::ViewDirection(ViewSpace::World));
    let facing = builder.dot(normal, view);
    let base = builder.lerp([0.2, 0.3, 0.8], detail, facing);
    let shader = builder.shader(NodeKind::Emission, [("color", base.into())]);
    builder.output([("surface", shader.into())]);
    let source = builder
        .finish()
        .expect("a valid graph")
        .material(&library, "hoisted")
        .expect("it generates")
        .source;

    let gate = line(&source, "if (dot_");
    let sampled = line(&source, ".sampled(");
    let owned = line(&source, "rikka_graph_fbm");
    assert_eq!(depth(sampled), depth(gate), "{source}");
    assert_eq!(depth(owned), depth(gate) + 4, "{source}");
}
