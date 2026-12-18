use rikka_renderer::Renderer;
use rikka_renderer_3d::glam::Vec3;
use rikka_renderer_3d::{MaterialDesc, Value};
use rikka_shader_graph::{Arg, Builder, GraphKind, Library};

use crate::support::{
    LIGHT, SIZE, alike, compiled, encoded, layered, material, near, one_layer, renderer, rgb,
    sphere_of, standard,
};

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

#[test]
fn even_mixes_of_principled_closures_draw_like_the_standard_template() {
    let mut renderer = renderer();
    let library = Library::standard();
    let graphed = compiled(&layered(&library), &library);
    let drawn = material(&mut renderer, MaterialDesc::new(graphed.template()));
    let mixed = sphere_of(&mut renderer, &[drawn], LIGHT);
    let one = standard(&mut renderer, &one_layer());
    assert!(rgb(&one, SIZE / 2, SIZE / 2) != [0, 0, 0]);
    if let Some((x, y)) = alike(&mixed, &one, 2) {
        panic!(
            "even layers differ from one at {x},{y}: {:?} against {:?}",
            rgb(&mixed, x, y),
            rgb(&one, x, y)
        );
    }
}
