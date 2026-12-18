use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{ShaderCompiler, Value};
use rikka_shader_compile::Material;
use rikka_shader_graph::{Arg, Builder, Graph, GraphKind, Library, NodeKind};

pub(crate) const LAYERS: usize = 4;

pub(crate) fn compile(graph: &Graph, library: &Library, compiler: &ShaderCompiler) -> Material {
    Material::compile(graph, library, compiler, "graph").unwrap_or_else(|error| {
        let source = graph
            .material(library, "graph")
            .map(|source| source.source)
            .unwrap_or_default();
        panic!("{error}\n{source}")
    })
}

pub(crate) fn layered(library: &Library) -> Graph {
    let mut builder = Builder::new(GraphKind::Material, library);
    let mut shaders: Vec<Arg> = (0..LAYERS)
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

pub(crate) fn one_layer() -> [(&'static str, Value); 3] {
    [
        ("base_color", Value::Vec3(Vec3::new(0.8, 0.45, 0.3))),
        ("specular_roughness", Value::Float(0.4)),
        ("coat_weight", Value::Float(0.3)),
    ]
}
