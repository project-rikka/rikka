use animator_look::{World, world_nodes};
use rikka_renderer_3d::Emitter;
use rikka_shader_graph::{Hint, PortDefault, PortSpec, SocketValue};

use crate::support::{Lookup, wired, world_of};

const SPRITE_ONLY: [&str; 5] = ["sprite", "columns", "rows", "frame_rate", "random_start"];

fn baseline(node: &str, port: &str) -> Vec<(&'static str, SocketValue)> {
    if node != "world.emitter" {
        return Vec::new();
    }
    match port {
        "radius" => vec![("shape", 1.0.into())],
        "extent" => vec![("shape", 2.0.into())],
        "angle" => vec![("shape", 4.0.into())],
        "length" => vec![("shape", 5.0.into())],
        "burst_time" | "burst_spread" | "burst_repeats" => vec![("burst_count", 5.0.into())],
        "burst_interval" => vec![("burst_count", 5.0.into()), ("burst_repeats", 1.0.into())],
        "attractor_position" | "attractor_strength" | "attractor_rate" => {
            vec![("attractor", 1.0.into())]
        }
        "ground_height" | "contact" | "restitution" | "friction" | "ground_fade" => {
            vec![("ground", 1.0.into())]
        }
        "facing_axis" => vec![("facing", 3.0.into())],
        "emission_end" => vec![("emission", 1000.0.into())],
        _ => Vec::new(),
    }
}

fn varied(port: &PortSpec) -> SocketValue {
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

fn rendered(world: &World) -> Vec<Emitter> {
    world.look(&mut Lookup::default()).emitters
}

#[test]
fn every_emitter_socket_reaches_the_rendered_emitter() {
    let emitters = world_nodes()
        .into_iter()
        .filter(|spec| spec.id.starts_with("world.emitter"));
    for spec in emitters {
        for port in spec
            .inputs
            .iter()
            .filter(|port| !SPRITE_ONLY.contains(&port.name))
        {
            let mut sockets = baseline(spec.id, port.name);
            let before = rendered(&world_of(&wired(&[(spec.id, sockets.clone())])));
            sockets.push((port.name, varied(port)));
            let after = rendered(&world_of(&wired(&[(spec.id, sockets)])));
            assert_ne!(before, after, "{} {} is lost", spec.id, port.name);
        }
    }
}
