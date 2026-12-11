use animator_look::world_nodes;
use rikka_shader_graph::{Hint, PortDefault, PortSpec, PortType, SocketValue, ValueType};

use crate::support::{wired, world_of};

fn varied(port: &PortSpec, held: Option<&SocketValue>) -> SocketValue {
    if port.ty == PortType::Value(ValueType::Texture) {
        return match (port.hint, held) {
            (Hint::Text, Some(_)) => "night".into(),
            (Hint::Text, None) => "miku".into(),
            _ => "assets/file.ies".into(),
        };
    }
    let PortDefault::Value(default) = port.default else {
        panic!("{} has a value default", port.name);
    };
    let first = default.component(0);
    match port.hint {
        Hint::Toggle => (1.0 - first).into(),
        Hint::Options(options) => ((first + 1.0) % options.len() as f32).into(),
        Hint::Integer => (first + 1.0).into(),
        _ => {
            let shifted: Vec<f32> = default.values().iter().map(|value| value + 0.25).collect();
            SocketValue::Number(
                rikka_shader_graph::Constant::from_slice(&shifted).expect("a value"),
            )
        }
    }
}

#[test]
fn every_world_socket_reaches_the_typed_world() {
    for spec in world_nodes() {
        let baseline: Vec<(&str, SocketValue)> = match spec.id {
            "world.override" => vec![("parameter", "day".into())],
            "world.backdrop" => vec![("video", "clip.mp4".into())],
            "world.light" => vec![("follows", 2.0.into()), ("holder", "lamp".into())],
            _ => Vec::new(),
        };
        let before = world_of(&wired(&[(spec.id, baseline.clone())]));
        for port in &spec.inputs {
            let held = baseline
                .iter()
                .find(|(name, _)| *name == port.name)
                .map(|(_, value)| value);
            let mut sockets: Vec<(&str, SocketValue)> = baseline
                .iter()
                .filter(|(name, _)| *name != port.name)
                .cloned()
                .collect();
            sockets.push((port.name, varied(port, held)));
            let after = world_of(&wired(&[(spec.id, sockets)]));
            assert_ne!(before, after, "{} {} is lost", spec.id, port.name);
        }
    }
}
