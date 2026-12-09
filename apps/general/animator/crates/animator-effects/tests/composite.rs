use animator_effects::{Section, duplicate, move_before, recipes, remove, set_on};
use animator_look::{default_composite, shared_library};
use rikka_shader_graph::GraphKind;

use crate::support::{add, assert_valid, listed, node_of};

fn named(list: &[(String, bool, Section)]) -> Vec<(&str, bool)> {
    list.iter().map(|(id, on, _)| (id.as_str(), *on)).collect()
}

#[test]
fn every_composite_recipe_adds_into_a_plannable_chain() {
    let library = shared_library();
    for recipe in recipes()
        .iter()
        .filter(|recipe| recipe.graph() == GraphKind::Composite)
    {
        let mut graph = default_composite(library).expect("the default composite builds");
        animator_effects::add(&mut graph, library, recipe)
            .unwrap_or_else(|error| panic!("{} is added: {error}", recipe.id));
        assert_valid(&graph);
        if let Err(error) = graph.composite(library) {
            panic!("{} plans: {error}", recipe.id);
        }
        let card = listed(&graph)
            .into_iter()
            .find(|(id, _, _)| id == recipe.id)
            .unwrap_or_else(|| panic!("{} shows as a card", recipe.id));
        assert!(card.1, "{} is on", recipe.id);
    }
}

#[test]
fn cards_land_on_their_side_of_the_tone_map() {
    let mut graph = default_composite(shared_library()).expect("the default composite builds");
    add(&mut graph, "film_grain");
    add(&mut graph, "vignette");
    let list = listed(&graph);
    let sections: Vec<(&str, Section)> = list
        .iter()
        .map(|(id, _, section)| (id.as_str(), *section))
        .collect();
    assert_eq!(
        sections,
        [
            ("exposure", Section::Scene),
            ("vignette", Section::Scene),
            ("tonemap", Section::Tone),
            ("film_grain", Section::Display),
        ]
    );
}

#[test]
fn switching_off_keeps_the_place_and_bypasses_the_effect() {
    let library = shared_library();
    let mut graph = default_composite(library).expect("the default composite builds");
    add(&mut graph, "vignette");
    add(&mut graph, "gaussian_blur");
    let vignette = node_of(&graph, "vignette");
    set_on(&mut graph, library, vignette, false).expect("it switches off");
    assert_valid(&graph);
    assert_eq!(
        named(&listed(&graph)),
        [
            ("exposure", true),
            ("vignette", false),
            ("gaussian_blur", true),
            ("tonemap", true),
        ]
    );
    let plan = graph.composite(library).expect("it plans");
    let before = plan.steps.len();
    set_on(&mut graph, library, vignette, true).expect("it switches back on");
    assert_eq!(
        named(&listed(&graph)),
        [
            ("exposure", true),
            ("vignette", true),
            ("gaussian_blur", true),
            ("tonemap", true),
        ]
    );
    assert!(graph.composite(library).expect("it plans").steps.len() > before);
}

#[test]
fn moving_duplicating_and_removing_keep_the_chain_whole() {
    let library = shared_library();
    let mut graph = default_composite(library).expect("the default composite builds");
    add(&mut graph, "vignette");
    add(&mut graph, "gaussian_blur");
    let exposure = node_of(&graph, "exposure");
    let blur = node_of(&graph, "gaussian_blur");
    move_before(&mut graph, library, blur, Some(exposure)).expect("it moves");
    assert_eq!(
        named(&listed(&graph)),
        [
            ("gaussian_blur", true),
            ("exposure", true),
            ("vignette", true),
            ("tonemap", true),
        ]
    );

    let vignette = node_of(&graph, "vignette");
    set_on(&mut graph, library, vignette, false).expect("it switches off");
    duplicate(&mut graph, library, blur).expect("it duplicates");
    remove(&mut graph, library, exposure).expect("it is removed");
    assert_valid(&graph);
    assert_eq!(
        named(&listed(&graph)),
        [
            ("gaussian_blur", true),
            ("gaussian_blur", true),
            ("vignette", false),
            ("tonemap", true),
        ]
    );
    graph.composite(library).expect("it still plans");
}
