mod parameters;

use std::collections::BTreeSet;

use rikka_shader_graph::{GraphKind, Library};
use rikka_shader_presets::presets;

#[test]
fn every_preset_builds_a_valid_material_under_a_unique_key() {
    let library = Library::standard();
    let all = presets();
    let mut keys = BTreeSet::new();
    for preset in &all {
        assert!(keys.insert(preset.key), "{} is listed twice", preset.key);
    }
    let graphs = parameters::built(&library, all);
    parameters::declare_the_shared_imports_alike(&graphs);
    parameters::feed_the_graph(&graphs);
    for (key, graph) in &graphs {
        assert_eq!(graph.kind(), GraphKind::Material, "{key}");
        graph
            .material(&library, key)
            .unwrap_or_else(|error| panic!("{key}: {error}"));
    }
}
