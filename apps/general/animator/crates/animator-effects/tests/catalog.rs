use std::collections::BTreeSet;

use animator_effects::{Family, control_key, family_key, option_key, recipes};
use animator_look::{default_composite, default_world, shared_library};
use rikka_i18n::I18n;
use rikka_shader_graph::{GraphKind, Hint, PortType, Scope};

fn wanted() -> BTreeSet<String> {
    let library = shared_library();
    let composite = default_composite(library).expect("the default composite builds");
    let world = default_world(library).expect("the default world builds");
    let material = animator_effects::new_material(library).expect("a new material builds");
    let mut keys: BTreeSet<String> = Family::ALL.into_iter().map(family_key).collect();
    for recipe in recipes() {
        keys.insert(recipe.title_key());
        let mut graph = match recipe.graph() {
            GraphKind::Composite => composite.clone(),
            GraphKind::World => world.clone(),
            GraphKind::Material => material.clone(),
        };
        let node = match recipe.is_base() {
            true => {
                let stack = animator_effects::Stack::read(&graph, library);
                stack.cards[0].node
            }
            false => animator_effects::add(&mut graph, library, recipe).expect("it is added"),
        };
        let kind = &graph.body().node(node).expect("the card exists").kind;
        let ports = graph
            .ports(library, &Scope::Main, kind)
            .expect("the card has ports");
        for port in ports
            .inputs
            .iter()
            .filter(|port| matches!(port.ty, PortType::Value(ty) if ty.is_number()))
        {
            keys.insert(control_key(&port.name));
            if let Hint::Options(options) = port.hint {
                keys.extend(options.iter().map(|option| option_key(option)));
            }
        }
    }
    keys
}

#[test]
fn every_word_easy_mode_shows_is_translated() {
    let i18n = I18n::builder()
        .embedded(animator_effects::CATALOGS)
        .locale("en")
        .build()
        .expect("the catalogs load");
    let missing: Vec<String> = wanted()
        .into_iter()
        .filter(|key| !i18n.contains(key))
        .collect();
    assert!(
        missing.is_empty(),
        "{} keys lack messages:\n{}",
        missing.len(),
        missing.join("\n")
    );
}
