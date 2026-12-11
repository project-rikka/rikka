use animator_look::world_outputs;
use rikka_shader_graph::{Behavior, Library, NodeSpec, PortType};

use crate::recipe::{Build, Family, Recipe, Section};

const PREFIX: &str = "world.";

fn family(id: &str) -> Family {
    match id {
        "sky" | "panorama" | "backdrop" | "fog" => Family::Sky,
        "stage_light" | "light" | "rig" => Family::Lighting,
        "floor" => Family::Stage,
        _ if id == "particles" || id.starts_with("emitter") => Family::Weather,
        _ => Family::Render,
    }
}

fn primary(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        "sky" => &["hour", "clouds", "haze"],
        "panorama" => &["image", "rotation", "intensity"],
        "fog" => &["density", "color", "height"],
        "backdrop" => &["color", "video", "fit", "start"],
        "stage_light" => &["color", "azimuth", "elevation"],
        "light" => &[
            "kind",
            "color",
            "intensity",
            "anchor",
            "elevation",
            "position",
            "yaw",
            "pitch",
            "follows",
            "holder",
            "bone",
        ],
        "rig" => &["figure", "color", "intensity"],
        "particles" => &["amount", "kind", "color"],
        "emitter" => &["shape", "rate", "speed"],
        "shadows" => &["tier", "contact"],
        "occlusion" => &["strength", "radius"],
        "reflections" => &["strength"],
        "illumination" => &["strength", "reach"],
        "lines" => &["strength", "color", "width"],
        "sampling" => &["antialiasing", "render_scale"],
        "override" => &["parameter", "figure", "value"],
        "floor" => &["kind", "color", "reflection"],
        _ if id.starts_with("emitter.") => &["amount", "tint"],
        _ => return None,
    })
}

fn port_of(spec: &NodeSpec) -> Option<&'static str> {
    let output = spec.outputs.first()?.ty;
    world_outputs()
        .into_iter()
        .find(|port| port.ty == output)
        .map(|port| port.name)
}

pub(super) fn recipes(library: &Library) -> Vec<Recipe> {
    library
        .specs()
        .filter(|spec| matches!(spec.behavior, Behavior::Record))
        .filter_map(|spec| {
            let id = spec.id.strip_prefix(PREFIX)?;
            let port = port_of(spec)?;
            let primary = match primary(id) {
                Some(named) => named.to_vec(),
                None => spec
                    .inputs
                    .iter()
                    .filter(|port| matches!(port.ty, PortType::Value(ty) if ty.is_number()))
                    .take(3)
                    .map(|port| port.name)
                    .collect(),
            };
            Some(Recipe {
                id,
                title: spec.title,
                family: family(id),
                section: Section::Port(port),
                primary,
                build: Build::Record(spec.id),
            })
        })
        .collect()
}
