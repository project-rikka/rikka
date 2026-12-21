use rikka_assist::{handles, tool_named};

#[derive(Clone, Copy)]
enum Pose {
    Look,
    Walk,
}

fn stem(pose: Pose) -> &'static str {
    match pose {
        Pose::Look => "look",
        Pose::Walk => "walk",
    }
}

#[test]
fn handles_number_repeated_names() {
    let names = ["Miku", "Rin", "Miku", "Miku", "Rin"].map(str::to_owned);
    assert_eq!(
        handles(names),
        ["Miku", "Rin", "Miku (2)", "Miku (3)", "Rin (2)"]
    );
}

#[test]
fn tool_named_finds_stems_and_lists_the_rest() {
    let tools = [Pose::Look, Pose::Walk];
    assert_eq!(
        stem(tool_named("Dance", &tools, stem, "walk").unwrap()),
        "walk"
    );
    assert_eq!(
        tool_named("Dance", &tools, stem, "run").err().unwrap(),
        "Dance has no tool \"run\"; its tools are look, walk"
    );
}
