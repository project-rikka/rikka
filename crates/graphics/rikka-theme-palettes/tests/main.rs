use std::process::Command;

#[test]
fn committed_palettes_are_current() {
    let folder = tempfile::tempdir().expect("a scratch folder is made");
    let output = folder.path().join("generated.json");
    let status = Command::new(env!("CARGO_BIN_EXE_rikka-theme-palettes"))
        .arg(&output)
        .status()
        .expect("the generator starts");
    assert!(status.success());

    let generated = std::fs::read_to_string(&output).expect("the generator wrote its file");
    let committed = std::fs::read_to_string("../rikka-theme/palettes.json")
        .expect("the committed file is read");
    assert!(
        generated == committed,
        "crates/graphics/rikka-theme/palettes.json is stale; regenerate it with `cargo xtask themes`"
    );
}
