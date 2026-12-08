mod layers;
mod parameters;

use rikka_shader_graph::Library;
use rikka_shader_presets::presets;

#[test]
fn a_preset_follows_the_import_and_usage_rules() {
    let library = Library::standard();
    let graphs = parameters::built(&library, presets().into_iter().take(1).collect());
    parameters::declare_the_shared_imports_alike(&graphs);
    parameters::feed_the_graph(&graphs);
}
