use std::process::Command;

#[test]
fn committed_catalog_is_current() {
    let folder = tempfile::tempdir().expect("a scratch folder is made");
    let output = folder.path().join("generated.json");
    let status = Command::new(env!("CARGO_BIN_EXE_settings-catalog"))
        .arg(&output)
        .status()
        .expect("the generator starts");
    assert!(status.success());

    let generated = std::fs::read_to_string(&output).expect("the generator wrote its file");
    let committed = std::fs::read_to_string("../../nix/dist/settings.json")
        .expect("the committed file is read");
    assert!(
        generated == committed,
        "nix/dist/settings.json is stale; regenerate it with `cargo xtask settings`"
    );
}
