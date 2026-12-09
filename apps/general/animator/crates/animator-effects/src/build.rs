use rikka_shader_graph::{
    Builder, Constant, Function, FunctionPort, Graph, GraphError, GraphKind, Hint, Layer, Library,
    NodeKind, Op, PortDefault, PortType, ValueType, Wire,
};
use rikka_shader_presets::layers::{self, Bundle, Control, SHADING_CONTROLS, Source, Wires};

use crate::recipe::{Build, Recipe};

pub const IMAGE: &str = "image";
pub const MIX: &str = "mix";
pub const REACH: &str = "reach";
pub const PRESENCE: &str = "presence";
pub const REACHES: &[&str] = &["everywhere", "figures", "background"];

pub(crate) struct Scratch {
    pub(crate) graph: Graph,
    pub(crate) function: String,
}

fn mix_port() -> FunctionPort {
    FunctionPort::new(MIX, ValueType::Float)
        .with_default(Constant::scalar(1.0))
        .with_hint(Hint::Range(0.0, 1.0))
}

fn reach_port() -> FunctionPort {
    FunctionPort::new(REACH, ValueType::Float)
        .with_default(Constant::scalar(0.0))
        .with_hint(Hint::Options(REACHES))
}

fn presence_port() -> FunctionPort {
    FunctionPort::new(PRESENCE, ValueType::Float)
        .with_default(Constant::scalar(1.0))
        .with_hint(Hint::Range(0.0, 1.0))
}

fn image_port() -> FunctionPort {
    FunctionPort::new(IMAGE, ValueType::Image)
}

fn first_error(error: rikka_shader_graph::Error) -> GraphError {
    error
        .0
        .into_iter()
        .next()
        .expect("a failed build reports an error")
}

fn reached(b: &mut Builder<'_>, image: &Wire, effected: Wire) -> Wire {
    let mix = b.function_input(MIX);
    let reach = b.function_input(REACH);
    let layers = b.layer(Layer::Layers);
    let figure = b.swizzle(layers, animator_look::FIGURE_CHANNEL);
    let background = b.op(Op::OneMinus, [(&figure).into()]);
    let picks = |b: &mut Builder<'_>, chosen: f32| {
        let away = b.subtract(&reach, chosen);
        let away = b.op(Op::Absolute, [away.into()]);
        let away = b.op(Op::Minimum, [away.into(), 1.0.into()]);
        b.op(Op::OneMinus, [away.into()])
    };
    let on_figures = picks(b, 1.0);
    let on_background = picks(b, 2.0);
    let figure_cut = b.subtract(figure, 1.0);
    let figure_cut = b.multiply(on_figures, figure_cut);
    let background_cut = b.subtract(background, 1.0);
    let background_cut = b.multiply(on_background, background_cut);
    let mask = b.add(figure_cut, background_cut);
    let mask = b.add(mask, 1.0);
    let weight = b.multiply(mix, mask);
    b.lerp(image, effected, weight)
}

fn filter_ports(library: &Library, id: &str) -> Vec<FunctionPort> {
    let Some(spec) = library.get(id) else {
        return Vec::new();
    };
    spec.inputs
        .iter()
        .skip(1)
        .filter_map(|port| {
            let PortType::Value(ty) = port.ty else {
                return None;
            };
            if ty == ValueType::Image {
                return None;
            }
            let held = FunctionPort::new(port.name, ty).with_hint(port.hint);
            Some(match port.default {
                PortDefault::Value(constant) => held.with_default(constant),
                PortDefault::Input(_) | PortDefault::Required | PortDefault::Empty => held,
            })
        })
        .collect()
}

fn composite_function(
    library: &Library,
    recipe: &Recipe,
    controls: Vec<FunctionPort>,
    body: impl FnOnce(&mut Builder<'_>, Wire) -> Wire,
) -> Result<Scratch, GraphError> {
    let mut inputs = vec![image_port()];
    inputs.extend(controls);
    inputs.extend([mix_port(), reach_port()]);
    let function = Function::new(inputs, vec![image_port()]).with_origin(recipe.id);
    let mut b = Builder::new(GraphKind::Composite, library);
    b.function(recipe.title, function, |b| {
        let image = b.function_input(IMAGE);
        let effected = body(b, image.clone());
        let result = reached(b, &image, effected);
        b.function_output(IMAGE, result);
    });
    let scene = b.layer(Layer::Image);
    let call = b.call(recipe.title, [(IMAGE, scene.into())]);
    let image = b.out(call, IMAGE);
    b.output([(IMAGE, image.into())]);
    let graph = b.finish().map_err(first_error)?;
    Ok(Scratch {
        graph,
        function: recipe.title.to_owned(),
    })
}

fn ports(controls: &[Control]) -> Vec<FunctionPort> {
    controls.iter().map(Control::port).collect()
}

fn mixed_bundle(b: &mut Builder<'_>, input: Bundle, layered: Bundle) -> Bundle {
    let mix = b.function_input(MIX);
    let presence = b.function_input(PRESENCE);
    let weight = b.multiply(mix, presence);
    let shader = |b: &mut Builder<'_>, from: &Wire, to: &Wire| {
        b.shader(
            NodeKind::MixShader,
            [
                ("a", from.into()),
                ("b", to.into()),
                ("factor", (&weight).into()),
            ],
        )
    };
    let surface = shader(b, &input.surface, &layered.surface);
    let outline = shader(b, &input.outline, &layered.outline);
    let alpha = b.lerp(&input.alpha, layered.alpha, &weight);
    let outline_width = b.lerp(&input.outline_width, layered.outline_width, &weight);
    Bundle {
        surface,
        alpha,
        outline,
        outline_width,
    }
}

fn material_layer(
    library: &Library,
    recipe: &Recipe,
    layer: &layers::Layer,
) -> Result<Scratch, GraphError> {
    let mut inputs = Bundle::ports();
    inputs.extend(ports(layer.controls));
    inputs.extend([mix_port(), presence_port()]);
    let function = Function::new(inputs, Bundle::ports()).with_origin(recipe.id);
    let mut b = Builder::new(GraphKind::Material, library);
    b.function(recipe.title, function, |b| {
        let input = Bundle::inputs(b);
        let controls = Wires::read(b, Source::FunctionInputs, layer.controls);
        let layered = (layer.build)(b, &controls, input.clone());
        mixed_bundle(b, input, layered).output(b);
    });
    let placeholder = Bundle::placeholder(&mut b);
    let call = b.call(recipe.title, placeholder.args());
    Bundle::of_node(&b, call).finish(&mut b);
    let graph = b.finish().map_err(first_error)?;
    Ok(Scratch {
        graph,
        function: recipe.title.to_owned(),
    })
}

fn shading(library: &Library, recipe: &Recipe) -> Result<Scratch, GraphError> {
    let function = Function::new(ports(SHADING_CONTROLS), Bundle::ports()).with_origin(recipe.id);
    let mut b = Builder::new(GraphKind::Material, library);
    b.function(recipe.title, function, |b| {
        let controls = Wires::read(b, Source::FunctionInputs, SHADING_CONTROLS);
        layers::shading(b, &controls).output(b);
    });
    let call = b.call(recipe.title, []);
    Bundle::of_node(&b, call).finish(&mut b);
    let graph = b.finish().map_err(first_error)?;
    Ok(Scratch {
        graph,
        function: recipe.title.to_owned(),
    })
}

pub(crate) fn scratch(library: &Library, recipe: &Recipe) -> Result<Option<Scratch>, GraphError> {
    let built = match recipe.build {
        Build::Filter(id) => {
            let ports = filter_ports(library, id);
            let names: Vec<String> = ports.iter().map(|port| port.name.clone()).collect();
            composite_function(library, recipe, ports, |b, image| {
                let node = b.external(id, [(IMAGE, image.into())]);
                for name in &names {
                    let wire = b.function_input(name);
                    b.set(node, name, wire);
                }
                b.out(node, IMAGE)
            })?
        }
        Build::Composed(composed) => {
            composite_function(library, recipe, ports(composed.controls), |b, image| {
                let controls = Wires::read(b, Source::FunctionInputs, composed.controls);
                (composed.build)(b, &controls, image)
            })?
        }
        Build::Shading => shading(library, recipe)?,
        Build::Layer(layer) => material_layer(library, recipe, layer)?,
        Build::Record(_) => return Ok(None),
    };
    Ok(Some(built))
}

pub fn new_material(library: &Library) -> crate::Result<Graph> {
    let recipe = crate::recipe::recipe(GraphKind::Material, crate::catalog::material::SHADING)
        .expect("the shading base is a recipe");
    Ok(shading(library, recipe)?.graph)
}
