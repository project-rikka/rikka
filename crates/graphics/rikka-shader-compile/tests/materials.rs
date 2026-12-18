use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{MaterialDesc, Value};
use rikka_shader_graph::{
    Arg, Builder, Constant, GraphKind, Input, Library, NodeKind, Scope, SocketRef, SocketValue,
};

use crate::support::{LIGHT, SIZE, compiled, material, renderer, rgb, sphere_of};

fn cel(library: &Library) -> Builder<'_> {
    let mut builder = Builder::new(GraphKind::Material, library);
    let normal = builder.input(Input::Normal(rikka_shader_graph::DirectionSpace::World));
    let toward = builder.input(Input::LightDirection);
    let facing = builder.dot(normal, toward);
    let band = builder.external(
        "npr.toon_step",
        [
            ("value", facing.into()),
            ("edge", 0.0.into()),
            ("feather", 0.0.into()),
        ],
    );
    let band = builder.out(band, "value");
    let color = builder.input(Input::LightColor);
    let lit = builder.multiply(color, band);
    let tinted = builder.multiply(lit, Arg::from([0.5, 0.25, 0.125]));
    let shader = builder.shader(NodeKind::Lighting, [("light", tinted.into())]);
    builder.output([("surface", shader.into())]);
    builder
}

#[test]
fn custom_lighting_runs_its_graph_once_per_light() {
    let mut renderer = renderer();
    let library = Library::standard();
    let graph = cel(&library).finish().expect("a valid graph");
    let graphed = compiled(&graph, &library);
    let drawn = material(&mut renderer, MaterialDesc::new(graphed.template()));
    let pixels = sphere_of(&mut renderer, &[drawn], Vec3::new(-1.0, 0.0, -0.2));

    let lit = rgb(&pixels, SIZE * 3 / 4, SIZE / 2);
    let dark = rgb(&pixels, SIZE / 4, SIZE / 2);
    assert_eq!(
        lit,
        [255, 188, 137],
        "two units of light times the tint, clamped and encoded"
    );
    assert_eq!(dark, [0, 0, 0], "the cel edge leaves the far side unlit");
}

#[test]
fn set_sockets_change_live_and_unset_ones_fold() {
    let mut renderer = renderer();
    let library = Library::standard();
    let mut builder = Builder::new(GraphKind::Material, &library);
    let glow = builder.node(NodeKind::Emission);
    builder.set(glow, "color", [1.0, 0.0, 0.0]);
    let shader = builder.out(glow, "shader");
    builder.output([("surface", shader.into())]);
    let graph = builder.finish().expect("a valid graph");
    let graphed = compiled(&graph, &library);
    let names: Vec<&str> = graphed
        .sockets()
        .iter()
        .map(|socket| socket.at.port.as_str())
        .collect();
    assert_eq!(
        names,
        ["color"],
        "only the set socket is a uniform; strength folds"
    );

    let drawn = material(&mut renderer, MaterialDesc::new(graphed.template()));
    let red = sphere_of(&mut renderer, &[drawn], LIGHT);
    assert_eq!(rgb(&red, SIZE / 2, SIZE / 2), [255, 0, 0]);

    let recoloured: Vec<(&str, Value)> = graphed
        .values(
            |at: &SocketRef| {
                (*at == SocketRef::new(Scope::Main, glow, "color"))
                    .then(|| SocketValue::Number(Constant::vec3(0.0, 0.0, 1.0)))
            },
            |_| None,
        )
        .collect();
    renderer
        .three()
        .set_material_values(drawn, &recoloured)
        .expect("the uniform takes the value");
    let blue = sphere_of(&mut renderer, &[drawn], LIGHT);
    assert_eq!(rgb(&blue, SIZE / 2, SIZE / 2), [0, 0, 255]);
}
