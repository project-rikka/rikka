use animator_effects::{Section, recipes, remove, set_on};
use animator_look::{default_world, shared_library};
use rikka_shader_graph::GraphKind;

use crate::support::{add, assert_valid, listed, node_of};

#[test]
fn every_world_recipe_attaches_to_its_port() {
    let library = shared_library();
    for recipe in recipes()
        .iter()
        .filter(|recipe| recipe.graph() == GraphKind::World)
    {
        let mut graph = default_world(library).expect("the default world builds");
        animator_effects::add(&mut graph, library, recipe)
            .unwrap_or_else(|error| panic!("{} is added: {error}", recipe.id));
        assert_valid(&graph);
        let card = listed(&graph)
            .into_iter()
            .find(|(id, on, _)| id == recipe.id && *on)
            .unwrap_or_else(|| panic!("{} shows as an attached card", recipe.id));
        assert_eq!(card.2, recipe.section);
    }
}

#[test]
fn single_ports_swap_and_list_ports_gather() {
    let library = shared_library();
    let mut graph = default_world(library).expect("the default world builds");
    add(&mut graph, "sky");
    let environment: Vec<(String, bool)> = listed(&graph)
        .into_iter()
        .filter(|(_, _, section)| *section == Section::Port("environment"))
        .map(|(id, on, _)| (id, on))
        .collect();
    assert_eq!(
        environment,
        [("sky".to_owned(), true), ("backdrop".to_owned(), false)]
    );
    let backdrop = node_of(&graph, "backdrop");
    set_on(&mut graph, library, backdrop, true).expect("it switches on");
    let on: Vec<String> = listed(&graph)
        .into_iter()
        .filter(|(_, on, section)| *on && *section == Section::Port("environment"))
        .map(|(id, _, _)| id)
        .collect();
    assert_eq!(on, ["backdrop"]);

    add(&mut graph, "light");
    add(&mut graph, "light");
    let lights = listed(&graph)
        .into_iter()
        .filter(|(id, on, _)| id == "light" && *on)
        .count();
    assert_eq!(lights, 2);
    let sky = node_of(&graph, "sky");
    remove(&mut graph, library, sky).expect("it is removed");
    assert_valid(&graph);
    assert!(listed(&graph).iter().all(|(id, _, _)| id != "sky"));
}
