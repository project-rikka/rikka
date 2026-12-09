use rikka_shader_presets::layers::{self, Control, SHADING_CONTROLS};

use crate::recipe::{Build, Family, Recipe, Section};

pub(crate) const SHADING: &str = "shading";

fn family(key: &str) -> Family {
    match key {
        "rim_light" | "screen_rim" | "highlight" | "outline" => Family::Edge,
        "color" | "posterize" | "hatching" | "halftone" => Family::Print,
        _ => Family::Surface,
    }
}

fn primary(controls: &[Control]) -> Vec<&'static str> {
    controls
        .iter()
        .filter(|control| control.primary)
        .map(|control| control.name)
        .collect()
}

pub(super) fn recipes() -> Vec<Recipe> {
    let shading = Recipe {
        id: SHADING,
        title: "Shading",
        family: Family::Shading,
        section: Section::Base,
        primary: primary(SHADING_CONTROLS),
        build: Build::Shading,
    };
    std::iter::once(shading)
        .chain(layers::layers().map(|layer| Recipe {
            id: layer.key,
            title: layer.title,
            family: family(layer.key),
            section: Section::Layer,
            primary: primary(layer.controls),
            build: Build::Layer(layer),
        }))
        .collect()
}
