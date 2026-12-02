use rikka_renderer::Renderer;
use rikka_renderer_3d::Three;
use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{
    Draw, Figure, Head, Light, MaterialDesc, MaterialId, ShadowQuality, TextureBinding, Value,
};
use rikka_shader_compile::Material;
use rikka_shader_graph::{
    Builder, Constant, GraphKind, Input, Library, NodeKind, Op, SocketRef, SocketValue, Wire,
};

use crate::support::{
    SCREEN_HALF, SIZE, compiled, compiler, frame, looked, material, pixels, quad, renderer, rgb,
    sphere_of,
};

fn lighting(builder: &mut Builder<'_>, value: Wire) {
    let color = builder.input(Input::LightColor);
    let lit = builder.multiply(color, value);
    let lit = builder.multiply(lit, 0.5);
    let shader = builder.shader(NodeKind::Lighting, [("light", lit.into())]);
    builder.output([("surface", shader.into())]);
}

fn retuned(
    renderer: &mut Renderer,
    graphed: &Material,
    drawn: MaterialId,
    settings: &[(&str, SocketValue)],
    binding: Option<TextureBinding>,
) {
    let values: Vec<(&str, Value)> = graphed
        .values(
            |at: &SocketRef| {
                settings
                    .iter()
                    .find(|(port, _)| *port == at.port)
                    .map(|(_, value)| value.clone())
            },
            |_| binding,
        )
        .collect();
    renderer
        .three()
        .set_material_values(drawn, &values)
        .expect("the uniforms take the values");
}

fn bright(color: [i32; 3]) -> i32 {
    color.into_iter().max().unwrap_or(0)
}

#[test]
fn toon_step_puts_the_cel_edge_where_the_light_crosses_it() {
    let library = Library::standard();
    let mut builder = Builder::new(GraphKind::Material, &library);
    let facing = builder.external("npr.wrap", [("wrap", 0.0.into())]);
    let facing = builder.out(facing, "value");
    let step = builder.external(
        "npr.toon_step",
        [
            ("value", facing.into()),
            ("edge", 0.5.into()),
            ("feather", 0.0.into()),
        ],
    );
    let step = builder.out(step, "value");
    lighting(&mut builder, step);
    let graph = builder.finish().expect("a valid graph");
    let graphed = compiled(&graph, &library, &compiler());
    let mut renderer = renderer();
    let drawn = material(&mut renderer, MaterialDesc::new(graphed.template()));
    let shot = sphere_of(&mut renderer, &[drawn], Vec3::new(-1.0, 0.0, 0.0));

    assert_eq!(
        rgb(&shot, 37, SIZE / 2),
        [0, 0, 0],
        "N·L below 0.5 is shadow"
    );
    assert_eq!(
        rgb(&shot, 44, SIZE / 2),
        [255, 255, 255],
        "N·L above 0.5 is fully lit"
    );
}

#[test]
fn sdf_face_shadow_follows_the_light_side_and_mirrors() {
    let library = Library::standard();
    let mut builder = Builder::new(GraphKind::Material, &library);
    let uv = builder.input(Input::Uv);
    let across = builder.swizzle(uv, "x");
    let mirrored = builder.op(Op::OneMinus, [across.clone().into()]);
    let face = builder.external(
        "npr.face_sdf",
        [
            ("sdf", across.into()),
            ("mirrored", mirrored.into()),
            ("mirror", 0.0.into()),
            ("softness", 0.0.into()),
        ],
    );
    let face = builder.out(face, "lit");
    lighting(&mut builder, face);
    let graph = builder.finish().expect("a valid graph");
    let graphed = compiled(&graph, &library, &compiler());
    let mut renderer = renderer();
    let drawn = material(&mut renderer, MaterialDesc::new(graphed.template()));
    let screen = quad(&mut renderer, SCREEN_HALF);

    let cases = [
        (Vec3::Z, Vec3::NEG_X, 0.0, [false, true]),
        (Vec3::Z, Vec3::X, 0.0, [true, false]),
        (Vec3::Z, Vec3::NEG_X, 1.0, [true, false]),
        (Vec3::NEG_Z, Vec3::NEG_X, 0.0, [true, false]),
        (Vec3::Z, Vec3::new(-1.0, 0.0, -1.0), 0.0, [true, true]),
    ];
    for (index, (forward, travel, mirror, expected)) in cases.into_iter().enumerate() {
        retuned(
            &mut renderer,
            &graphed,
            drawn,
            &[("mirror", SocketValue::Number(Constant::scalar(mirror)))],
            None,
        );
        let mut frame = frame();
        looked(&mut frame);
        let figure = frame.figure(Figure {
            head: Some(Head {
                center: Vec3::ZERO,
                forward,
                up: Vec3::Y,
                radius: 0.5,
            }),
            ..Figure::default()
        });
        frame.light(
            Light::directional(travel)
                .intensity(2.0)
                .shadow(ShadowQuality::None),
        );
        frame.draw(Draw::new(screen, drawn).figure(figure));
        let shot = pixels(&mut renderer, &frame);
        let lit = [16, 48].map(|x| bright(rgb(&shot, x, SIZE / 2)) > 64);
        assert_eq!(lit, expected, "case {index}: left and right halves");
    }
}
