use rikka_shader_graph::{Builder, Function, GraphKind, Library};
use rikka_shader_presets::layers::{self, Bundle, Control, SHADING_CONTROLS, Source, Wires};

fn ports(controls: &[Control]) -> Vec<rikka_shader_graph::FunctionPort> {
    controls.iter().map(Control::port).collect()
}

#[test]
fn the_shading_base_and_every_layer_chain_into_one_valid_graph() {
    let library = Library::standard();
    let mut b = Builder::new(GraphKind::Material, &library);
    b.function(
        "Shading",
        Function::new(ports(SHADING_CONTROLS), Bundle::ports()),
        |b| {
            let controls = Wires::read(b, Source::FunctionInputs, SHADING_CONTROLS);
            layers::shading(b, &controls).output(b);
        },
    );
    let base = b.call("Shading", []);
    let mut bundle = Bundle::of_node(&b, base);
    for layer in layers::layers() {
        let mut inputs = Bundle::ports();
        inputs.extend(ports(layer.controls));
        b.function(layer.title, Function::new(inputs, Bundle::ports()), |b| {
            let input = Bundle::inputs(b);
            let controls = Wires::read(b, Source::FunctionInputs, layer.controls);
            (layer.build)(b, &controls, input).output(b);
        });
        let call = b.call(layer.title, bundle.args());
        bundle = Bundle::of_node(&b, call);
    }
    bundle.finish(&mut b);
    let graph = b.finish().expect("the stack validates");
    if let Err(error) = graph.material(&library, "stack") {
        panic!("the stack generates a material: {error}");
    }
}

#[test]
fn layer_keys_are_unique_and_every_layer_has_a_primary_control() {
    let mut keys: Vec<&str> = layers::layers().map(|layer| layer.key).collect();
    let count = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), count);
    for layer in layers::layers() {
        assert!(
            layer.controls.iter().any(|control| control.primary),
            "{} shows a control on its card",
            layer.key
        );
    }
}
