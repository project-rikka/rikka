use animator_effects::{Form, Section, duplicate, new_material, presence, recipes, remove, set_on};
use animator_look::shared_library;
use rikka_shader_graph::GraphKind;

use crate::support::{add, assert_valid, cards, listed, node_of};

#[test]
fn every_layer_stacks_on_the_shading_base_and_generates_a_material() {
    let library = shared_library();
    let mut graph = new_material(library).expect("a new material builds");
    for recipe in recipes()
        .iter()
        .filter(|recipe| recipe.graph() == GraphKind::Material && !recipe.is_base())
    {
        animator_effects::add(&mut graph, library, recipe)
            .unwrap_or_else(|error| panic!("{} is added: {error}", recipe.id));
    }
    assert_valid(&graph);
    if let Err(error) = graph.material(library, "stack") {
        panic!("the stack generates a material: {error}");
    }
    let list = listed(&graph);
    assert_eq!(list[0], ("shading".to_owned(), true, Section::Base));
    assert!(
        list[1..]
            .iter()
            .all(|(_, on, section)| *on && *section == Section::Layer)
    );
}

#[test]
fn layers_stack_on_any_material_graph() {
    let library = shared_library();
    let preset = rikka_shader_presets::preset("mmd").expect("the mmd preset exists");
    let mut graph = preset.graph(library).expect("the preset builds");
    add(&mut graph, "rim_light");
    add(&mut graph, "outline");
    assert_valid(&graph);
    graph
        .material(library, "stack")
        .expect("the stack generates a material");
    let found = cards(&graph);
    assert_eq!(found[0].form, Form::Custom);
    assert_eq!(found[0].section, Section::Base);
    assert_eq!(found.len(), 3);
}

#[test]
fn dissolving_an_mmd_material_cuts_its_shadow_too() {
    let library = shared_library();
    let preset = rikka_shader_presets::preset("mmd").expect("the mmd preset exists");
    let mut graph = preset.graph(library).expect("the preset builds");
    add(&mut graph, "dissolve");
    let source = graph
        .material(library, "dissolving")
        .expect("the stack generates a material")
        .source;
    let (_, coverage) = source
        .split_once("override float coverage")
        .expect("the material is cut out");
    let (coverage, _) = coverage.split_once("\n    }").expect("a function body");
    assert!(coverage.contains("base_texture"), "{coverage}");
    assert!(coverage.contains("step("), "{coverage}");
}

#[test]
fn part_choices_add_a_slot_parameter_that_leaves_with_the_card() {
    let library = shared_library();
    let mut graph = new_material(library).expect("a new material builds");
    add(&mut graph, "glow");
    let glow = node_of(&graph, "glow");
    let name = presence(&mut graph, library, glow).expect("a presence parameter is made");
    assert!(graph.parameter(&name).is_some());
    assert_eq!(
        presence(&mut graph, library, glow).expect("it is found again"),
        name
    );
    assert_eq!(cards(&graph)[1].presence.as_deref(), Some(name.as_str()));
    set_on(&mut graph, library, glow, false).expect("it switches off");
    let copy = duplicate(&mut graph, library, glow).expect("it duplicates");
    let copied = cards(&graph)
        .into_iter()
        .find(|card| card.node == copy)
        .expect("the copy is a card");
    assert_eq!(copied.presence.as_deref(), Some(name.as_str()));
    graph
        .material(library, "stack")
        .expect("the stack generates a material");
    let glowing = |graph: &rikka_shader_graph::Graph| {
        graph
            .functions()
            .values()
            .any(|function| function.origin.as_deref() == Some("glow"))
    };
    remove(&mut graph, library, glow).expect("it is removed");
    assert!(graph.parameter(&name).is_some() && glowing(&graph));
    remove(&mut graph, library, copy).expect("the copy is removed");
    assert!(graph.parameter(&name).is_none() && !glowing(&graph));
    assert_valid(&graph);
}
