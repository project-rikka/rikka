use animator_body::{Faces, Morph, group_sides};
use rikka_mmd::{Pmx, PmxMorph, PmxOffsets, PmxPanel};
use rikka_model_core::{ModelBuilder, Node};

fn named(names: &[&str]) -> Faces {
    let mut builder = ModelBuilder::new();
    builder.add_node(Node::new("root"));
    let mut model = builder.finish().expect("one node is a model");
    model.extensions.insert(Pmx {
        morphs: names
            .iter()
            .map(|name| PmxMorph {
                name: (*name).to_owned(),
                english_name: String::new(),
                panel: PmxPanel::Other,
                offsets: PmxOffsets::Group(Vec::new()),
            })
            .collect(),
        ..Pmx::default()
    });
    Faces::from_model(&model)
}

#[test]
fn sided_morphs_group_by_shared_name() {
    let faces = named(&[
        "真面目",
        "真面目左",
        "真面目右",
        "上右",
        "eye_R",
        "eye_L",
        "ウィンク右",
        "ウィンク",
        "blink",
        "blinkLeft",
        "blinkRight",
        "BAR",
        "左手",
    ]);
    let name =
        |morph: Option<&Morph>| morph.map_or("-".to_owned(), |morph| morph.name().to_owned());
    let gathered: Vec<String> = group_sides(faces.morphs())
        .iter()
        .map(|sided| {
            format!(
                "{}: {} {} {}",
                sided.name,
                name(sided.whole),
                name(sided.left),
                name(sided.right)
            )
        })
        .collect();
    assert_eq!(
        gathered,
        [
            "真面目: 真面目 真面目左 真面目右",
            "上右: 上右 - -",
            "eye: - eye_L eye_R",
            "ウィンク: ウィンク - ウィンク右",
            "blink: blink blinkLeft blinkRight",
            "BAR: BAR - -",
            "左手: 左手 - -",
        ]
    );
}
