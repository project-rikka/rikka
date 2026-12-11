use std::path::PathBuf;

use animator_screen::{
    Display, FIT_OPTIONS, Fit, Footage, IMAGES, SOURCE_OPTIONS, Source, SourceKind, Timing, VIDEOS,
};
use rikka_mmd::FRAMES_PER_SECOND;
use rikka_renderer_3d::MAX_SCREENS;
use rikka_shader_graph::{
    Arg, Behavior, Builder, Category, FunctionCode, Graph, GraphKind, Hint, Hosts, Input, Library,
    NodeId, NodeKind, NodeSpec, PortSpec, PositionSpace, Scope, SocketRef, SocketValue, ValueType,
};

use crate::error::Error;
use crate::graph_ref::GraphRef;
use crate::plans::Evaluated;

pub const SCREEN_NODE: &str = "screen.display";

pub const SOURCE: &str = "source";
pub const CAMERA: &str = "camera";
pub const VIDEO: &str = "video";
pub const IMAGE: &str = "image";
pub const START: &str = "start";
pub const SPEED: &str = "speed";
pub const LOOP: &str = "loop";
pub const TRIM_IN: &str = "trim_in";
pub const TRIM_OUT: &str = "trim_out";
pub const FIT: &str = "fit";
pub const SLOT: &str = "slot";
pub const BRIGHTNESS: &str = "brightness";
pub const SOFTNESS: &str = "softness";

pub const SCREEN_MATERIAL: &str = "Screen";
pub const MIRROR_MATERIAL: &str = "Mirror";

const MIRROR_BRIGHTNESS: f32 = 0.9;
const MIRROR_TINT: [f32; 3] = [0.96, 0.98, 1.0];
const LONGEST_TRIM: f32 = 600.0;

const CODE: &str = "(rikka_screen_soft($context.frame, uint(max({slot}, 0.0) + 0.5), {uv}, {position}, {softness}) * float4(float3({brightness}), 1.0))";

const DOC: &str = "Shows a live picture on the surface: another camera item's view, a video file in step with the timeline, a picture, or a mirror reflection of the scene. Animator renders the source each frame and fills the slot; brightness scales the shown colour and softness blurs it slightly (a frosted mirror). Video start is the timeline frame of its first frame, speed and loop set how it plays, trim in and out cut it in seconds (out 0 plays to the end), and fit chooses how a source of another shape covers the surface.";

fn text(name: &'static str) -> PortSpec {
    PortSpec::empty(name, ValueType::Texture).hint(Hint::Text)
}

fn file(name: &'static str, extensions: &'static [&'static str]) -> PortSpec {
    PortSpec::empty(name, ValueType::Texture).hint(Hint::File(extensions))
}

#[must_use]
pub fn screen_node() -> NodeSpec {
    NodeSpec {
        id: SCREEN_NODE,
        title: "Screen",
        category: Category::Texture,
        doc: DOC,
        hosts: Hosts::MATERIAL,
        inputs: vec![
            PortSpec::options(SOURCE, SOURCE_OPTIONS, SourceKind::Off.option()).host_read(),
            text(CAMERA).host_read(),
            file(VIDEO, VIDEOS).host_read(),
            file(IMAGE, IMAGES).host_read(),
            PortSpec::number(START, 0.0).hint(Hint::Integer).host_read(),
            PortSpec::number(SPEED, 1.0).soft(0.0, 4.0).host_read(),
            PortSpec::toggle(LOOP, false).host_read(),
            PortSpec::number(TRIM_IN, 0.0)
                .soft(0.0, LONGEST_TRIM)
                .host_read(),
            PortSpec::number(TRIM_OUT, 0.0)
                .soft(0.0, LONGEST_TRIM)
                .host_read(),
            PortSpec::options(FIT, FIT_OPTIONS, Fit::Fill.option()).host_read(),
            PortSpec::number(SLOT, MAX_SCREENS as f32)
                .hint(Hint::Integer)
                .host_written(),
            PortSpec::number(BRIGHTNESS, 1.0).soft(0.0, 4.0),
            PortSpec::number(SOFTNESS, 0.0).range(0.0, 1.0),
            PortSpec::context("uv", ValueType::Float2, Input::Uv),
            PortSpec::context(
                "position",
                ValueType::Float3,
                Input::Position(PositionSpace::World),
            ),
        ],
        outputs: vec![
            PortSpec::output("color", ValueType::Float3),
            PortSpec::output("alpha", ValueType::Float),
        ],
        behavior: Behavior::Function(FunctionCode::packed(
            CODE,
            "float4",
            &[("color", ".rgb"), ("alpha", ".a")],
        )),
    }
}

#[must_use]
pub fn reads(source: SourceKind, port: &str) -> bool {
    match port {
        SLOT => false,
        CAMERA => source == SourceKind::Camera,
        VIDEO | START | SPEED | LOOP | TRIM_IN | TRIM_OUT => source == SourceKind::Video,
        IMAGE => source == SourceKind::Image,
        FIT => matches!(
            source,
            SourceKind::Camera | SourceKind::Video | SourceKind::Image
        ),
        _ => true,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScreenNode {
    pub scope: Scope,
    pub node: NodeId,
}

impl ScreenNode {
    #[must_use]
    pub fn socket(&self, port: &str) -> SocketRef {
        SocketRef::new(self.scope.clone(), self.node, port)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScreenUse {
    pub node: ScreenNode,
    pub display: Display,
    pub brightness: f32,
}

impl ScreenUse {
    pub fn read(node: ScreenNode, read: &dyn Fn(&str) -> Option<SocketValue>) -> Self {
        Self {
            node,
            display: display_of(read),
            brightness: number(read, BRIGHTNESS, 1.0),
        }
    }
}

#[must_use]
pub fn screen_nodes(graph: &Graph) -> Vec<ScreenNode> {
    graph
        .scopes()
        .flat_map(|(scope, body)| {
            body.nodes()
                .iter()
                .filter(|(_, node)| matches!(&node.kind, NodeKind::Extern(id) if id == SCREEN_NODE))
                .map(move |(id, _)| ScreenNode {
                    scope: scope.clone(),
                    node: *id,
                })
        })
        .collect()
}

impl Evaluated<'_> {
    #[must_use]
    pub fn screens(&self, key: &str) -> Vec<ScreenUse> {
        let graph = GraphRef::Material(key.to_owned());
        let Some(held) = self.look().graph(&graph) else {
            return Vec::new();
        };
        screen_nodes(held)
            .into_iter()
            .map(|node| {
                let at = node.clone();
                ScreenUse::read(node, &|port: &str| self.socket(&graph, &at.socket(port)))
            })
            .collect()
    }
}

fn number(read: &dyn Fn(&str) -> Option<SocketValue>, port: &str, default: f32) -> f32 {
    read(port)
        .and_then(|value| value.number())
        .map_or(default, |constant| constant.component(0))
}

fn asset(read: &dyn Fn(&str) -> Option<SocketValue>, port: &str) -> Option<String> {
    read(port)
        .and_then(|value| value.asset().map(str::to_owned))
        .filter(|asset| !asset.trim().is_empty())
}

fn display_of(read: &dyn Fn(&str) -> Option<SocketValue>) -> Display {
    let defaults = Timing::default();
    let source = match SourceKind::from_option(number(read, SOURCE, 0.0)) {
        SourceKind::Off => Source::Off,
        SourceKind::Camera => Source::Camera(asset(read, CAMERA).unwrap_or_default()),
        SourceKind::Video => asset(read, VIDEO).map_or(Source::Off, |path| {
            Source::Video(Footage {
                path: PathBuf::from(path),
                timing: Timing {
                    start: number(read, START, 0.0) / FRAMES_PER_SECOND,
                    speed: number(read, SPEED, defaults.speed),
                    looping: number(read, LOOP, 0.0) >= 0.5,
                    trim_in: number(read, TRIM_IN, 0.0),
                    trim_out: number(read, TRIM_OUT, 0.0),
                },
            })
        }),
        SourceKind::Image => {
            asset(read, IMAGE).map_or(Source::Off, |path| Source::Image(path.into()))
        }
        SourceKind::Mirror => Source::Mirror,
    };
    Display {
        source,
        fit: Fit::from_option(number(read, FIT, 0.0)),
    }
}

#[must_use]
pub fn screen_sockets(display: &Display) -> Vec<(&'static str, SocketValue)> {
    let number = |value: f32| SocketValue::from(value);
    let mut sockets = vec![
        (SOURCE, number(display.source.kind().option() as f32)),
        (FIT, number(display.fit.option() as f32)),
    ];
    match &display.source {
        Source::Off | Source::Mirror => {}
        Source::Camera(name) => sockets.push((CAMERA, SocketValue::Asset(name.clone()))),
        Source::Video(footage) => {
            let timing = footage.timing;
            sockets.extend([
                (
                    VIDEO,
                    SocketValue::Asset(footage.path.to_string_lossy().into_owned()),
                ),
                (START, number((timing.start * FRAMES_PER_SECOND).round())),
                (SPEED, number(timing.speed)),
                (LOOP, number(f32::from(u8::from(timing.looping)))),
                (TRIM_IN, number(timing.trim_in)),
                (TRIM_OUT, number(timing.trim_out)),
            ]);
        }
        Source::Image(path) => sockets.push((
            IMAGE,
            SocketValue::Asset(path.to_string_lossy().into_owned()),
        )),
    }
    sockets
}

fn finished(builder: Builder<'_>, key: &str) -> Result<Graph, Error> {
    builder.finish().map_err(|source| Error::Graph {
        graph: GraphRef::Material(key.to_owned()),
        source,
    })
}

pub fn screen_material(library: &Library, display: &Display) -> Result<Graph, Error> {
    let mut builder = Builder::new(GraphKind::Material, library);
    let inputs: Vec<(&str, Arg)> = screen_sockets(display)
        .into_iter()
        .map(|(port, value)| (port, Arg::Value(value)))
        .collect();
    let screen = builder.external(SCREEN_NODE, []);
    for (port, value) in inputs {
        builder.set(screen, port, value);
    }
    let color = builder.out(screen, "color");
    let emission = builder.shader(NodeKind::Emission, [("color", color.into())]);
    builder.output([("surface", emission.into())]);
    finished(builder, SCREEN_MATERIAL)
}

pub fn mirror_material(library: &Library) -> Result<Graph, Error> {
    let mut builder = Builder::new(GraphKind::Material, library);
    let mirror = Display {
        source: Source::Mirror,
        fit: Fit::Stretch,
    };
    let screen = builder.external(SCREEN_NODE, [(BRIGHTNESS, MIRROR_BRIGHTNESS.into())]);
    for (port, value) in screen_sockets(&mirror) {
        builder.set(screen, port, Arg::Value(value));
    }
    let color = builder.out(screen, "color");
    let tinted = builder.multiply(color, MIRROR_TINT);
    let emission = builder.shader(NodeKind::Emission, [("color", tinted.into())]);
    builder.output([("surface", emission.into())]);
    finished(builder, MIRROR_MATERIAL)
}
