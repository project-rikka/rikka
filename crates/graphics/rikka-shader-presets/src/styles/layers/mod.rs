mod light;
mod line;
mod print;
mod surface;

use rikka_shader_graph::{
    Arg, Builder, Constant, FunctionPort, Hint, NodeKind, ParameterDecl, ValueType, Wire,
};

use rikka_slang::{Hint as SchemaHint, TextureKind};

use super::kit;

pub use super::hybrid::{SHADING_CONTROLS, shading};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Control {
    pub name: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub ty: ValueType,
    pub default: Option<Constant>,
    pub hint: Hint,
    pub primary: bool,
}

impl Control {
    const fn new(
        name: &'static str,
        label: &'static str,
        ty: ValueType,
        default: Option<Constant>,
        hint: Hint,
    ) -> Self {
        Self {
            name,
            label,
            group: "",
            ty,
            default,
            hint,
            primary: false,
        }
    }

    pub const fn number(name: &'static str, label: &'static str, value: f32) -> Self {
        Self::new(
            name,
            label,
            ValueType::Float,
            Some(Constant::scalar(value)),
            Hint::None,
        )
    }

    pub const fn unit(name: &'static str, label: &'static str, value: f32) -> Self {
        Self::number(name, label, value).range(0.0, 1.0)
    }

    pub const fn color(name: &'static str, label: &'static str, value: [f32; 3]) -> Self {
        Self::new(
            name,
            label,
            ValueType::Float3,
            Some(Constant::vec3(value[0], value[1], value[2])),
            Hint::Color,
        )
    }

    pub const fn toggle(name: &'static str, label: &'static str, on: bool) -> Self {
        let value = if on { 1.0 } else { 0.0 };
        Self::new(
            name,
            label,
            ValueType::Float,
            Some(Constant::scalar(value)),
            Hint::Toggle,
        )
    }

    pub const fn options(
        name: &'static str,
        label: &'static str,
        options: &'static [&'static str],
        chosen: u32,
    ) -> Self {
        Self::new(
            name,
            label,
            ValueType::Float,
            Some(Constant::scalar(chosen as f32)),
            Hint::Options(options),
        )
    }

    pub const fn plane(name: &'static str, label: &'static str, value: [f32; 2]) -> Self {
        Self::new(
            name,
            label,
            ValueType::Float2,
            Some(Constant::vec2(value[0], value[1])),
            Hint::None,
        )
    }

    pub const fn angle(name: &'static str, label: &'static str, radians: f32) -> Self {
        Self::new(
            name,
            label,
            ValueType::Float,
            Some(Constant::scalar(radians)),
            Hint::Angle,
        )
    }

    pub const fn texture(name: &'static str, label: &'static str, kind: TextureKind) -> Self {
        Self::new(name, label, ValueType::Texture, None, Hint::Texture(kind))
    }

    pub const fn range(mut self, low: f32, high: f32) -> Self {
        self.hint = Hint::Range(low, high);
        self
    }

    pub const fn soft(mut self, low: f32, high: f32) -> Self {
        self.hint = Hint::Soft(low, high);
        self
    }

    pub const fn integer(mut self) -> Self {
        self.hint = Hint::Integer;
        self
    }

    pub const fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    pub const fn group(mut self, group: &'static str) -> Self {
        self.group = group;
        self
    }

    pub fn port(&self) -> FunctionPort {
        let port = FunctionPort::new(self.name, self.ty).with_hint(self.hint);
        match self.default {
            Some(default) => port.with_default(default),
            None => port,
        }
    }

    fn parameter(&self) -> ParameterDecl {
        let scalar = self.default.map_or(0.0, |default| default.values()[0]);
        let decl = match (self.hint, self.ty) {
            (Hint::Texture(kind), _) => kit::texture(self.name, kind),
            (_, ValueType::Float2) => {
                let [x, y] = self
                    .default
                    .map_or([0.0; 2], |default| [0, 1].map(|at| default.values()[at]));
                kit::vector2(self.name, [x, y])
            }
            (Hint::Color, _) => {
                let [r, g, b] = self
                    .default
                    .map_or([1.0; 3], |default| [0, 1, 2].map(|at| default.values()[at]));
                kit::color(self.name, [r, g, b])
            }
            (Hint::Toggle, _) => kit::toggle(self.name, scalar > 0.5),
            (Hint::Options(options), _) => kit::options(self.name, options, scalar as u32),
            (Hint::Range(low, high), _) => {
                ParameterDecl::float(self.name, scalar).with_range(low, high)
            }
            (Hint::Soft(low, high), _) => {
                ParameterDecl::float(self.name, scalar).with_soft_range(low, high)
            }
            (Hint::Angle, _) => {
                ParameterDecl::float(self.name, scalar).with_hint(SchemaHint::Angle)
            }
            _ => ParameterDecl::float(self.name, scalar),
        };
        let decl = decl.with_label(self.label);
        match self.group.is_empty() {
            true => decl,
            false => decl.with_group(self.group),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Parameters,
    FunctionInputs,
}

#[derive(Clone, Debug)]
pub struct Wires(Vec<(&'static str, Wire)>);

impl Wires {
    pub fn read(builder: &mut Builder<'_>, source: Source, controls: &[Control]) -> Self {
        Self(
            controls
                .iter()
                .map(|control| {
                    let wire = match source {
                        Source::Parameters => builder.parameter(control.parameter()),
                        Source::FunctionInputs => builder.function_input(control.name),
                    };
                    (control.name, wire)
                })
                .collect(),
        )
    }

    pub fn get(&self, name: &str) -> &Wire {
        self.0
            .iter()
            .find(|(held, _)| *held == name)
            .map(|(_, wire)| wire)
            .unwrap_or_else(|| panic!("the layer declares control {name}"))
    }
}

pub const SURFACE: &str = "surface";
pub const ALPHA: &str = "alpha";
pub const OUTLINE: &str = "outline";
pub const OUTLINE_WIDTH: &str = "outline_width";

const BUNDLE: [(&str, ValueType); 4] = [
    (SURFACE, ValueType::Shader),
    (ALPHA, ValueType::Float),
    (OUTLINE, ValueType::Shader),
    (OUTLINE_WIDTH, ValueType::Float),
];

#[derive(Clone, Debug)]
pub struct Bundle {
    pub surface: Wire,
    pub alpha: Wire,
    pub outline: Wire,
    pub outline_width: Wire,
}

impl Bundle {
    pub fn names() -> [&'static str; 4] {
        BUNDLE.map(|(name, _)| name)
    }

    pub fn ports() -> Vec<FunctionPort> {
        BUNDLE
            .iter()
            .map(|(name, ty)| {
                let port = FunctionPort::new(*name, *ty);
                match *name {
                    ALPHA => port.with_default(Constant::scalar(1.0)),
                    OUTLINE_WIDTH => port.with_default(Constant::scalar(0.0)),
                    _ => port,
                }
            })
            .collect()
    }

    pub fn inputs(builder: &mut Builder<'_>) -> Self {
        Self {
            surface: builder.function_input(SURFACE),
            alpha: builder.function_input(ALPHA),
            outline: builder.function_input(OUTLINE),
            outline_width: builder.function_input(OUTLINE_WIDTH),
        }
    }

    pub fn placeholder(builder: &mut Builder<'_>) -> Self {
        let black = || [0.0, 0.0, 0.0];
        Self {
            surface: builder.shader(NodeKind::Emission, [("color", black().into())]),
            alpha: builder.constant(Constant::scalar(1.0)),
            outline: builder.shader(NodeKind::Emission, [("color", black().into())]),
            outline_width: builder.constant(Constant::scalar(0.0)),
        }
    }

    pub fn of_node(builder: &Builder<'_>, node: rikka_shader_graph::NodeId) -> Self {
        Self {
            surface: builder.out(node, SURFACE),
            alpha: builder.out(node, ALPHA),
            outline: builder.out(node, OUTLINE),
            outline_width: builder.out(node, OUTLINE_WIDTH),
        }
    }

    pub fn args(&self) -> [(&'static str, rikka_shader_graph::Arg); 4] {
        [
            (SURFACE, (&self.surface).into()),
            (ALPHA, (&self.alpha).into()),
            (OUTLINE, (&self.outline).into()),
            (OUTLINE_WIDTH, (&self.outline_width).into()),
        ]
    }

    pub fn output(self, builder: &mut Builder<'_>) {
        builder
            .function_output(SURFACE, self.surface)
            .function_output(ALPHA, self.alpha)
            .function_output(OUTLINE, self.outline)
            .function_output(OUTLINE_WIDTH, self.outline_width);
    }

    pub fn finish(self, builder: &mut Builder<'_>) {
        builder.output(self.args());
    }

    fn repaint(self, builder: &mut Builder<'_>, color: Wire) -> Self {
        Self {
            surface: kit::emission(builder, color),
            ..self
        }
    }

    fn emit_over(self, builder: &mut Builder<'_>, light: Wire) -> Self {
        let glow = kit::emission(builder, light);
        Self {
            surface: kit::add_shader(builder, &self.surface, &glow),
            ..self
        }
    }

    fn light_over(self, builder: &mut Builder<'_>, light: &Wire) -> Self {
        let ambient = builder.constant(Constant::vec3(0.0, 0.0, 0.0));
        let lit = kit::lighting(builder, light, &ambient);
        Self {
            surface: kit::add_shader(builder, &self.surface, &lit),
            ..self
        }
    }
}

fn fresnel(builder: &mut Builder<'_>, power: impl Into<Arg>) -> Wire {
    let normal = kit::normal(builder);
    let view = kit::view(builder);
    kit::value(
        builder,
        "npr.fresnel_rim",
        "value",
        [
            ("normal", normal.into()),
            ("view", view.into()),
            ("power", power.into()),
        ],
    )
}

#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub key: &'static str,
    pub title: &'static str,
    pub controls: &'static [Control],
    pub build: fn(&mut Builder<'_>, &Wires, Bundle) -> Bundle,
}

const SETS: &[&[Layer]] = &[light::LAYERS, line::LAYERS, surface::LAYERS, print::LAYERS];

pub fn layers() -> impl Iterator<Item = &'static Layer> {
    SETS.iter().flat_map(|set| set.iter())
}
