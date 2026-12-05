use launcher_release::{Error, Manifest, Requirement};

const PUBLISHED: &str =
    "apps/general/launcher/crates/launcher-release/tests/data/rikka-launcher.json";

fn published() -> serde_json::Value {
    let bytes = std::fs::read(PUBLISHED).expect("the published manifest is readable");
    serde_json::from_slice(&bytes).expect("the published manifest is JSON")
}

#[test]
fn the_published_format_parses() {
    let manifest = Manifest::from_json(&serde_json::to_vec(&published()).expect("serializes"))
        .expect("manifest parses");
    assert_eq!(manifest.version.to_string(), "0.5.0");
    assert_eq!(
        manifest.game.target().loader_profile(),
        "fabric-loader-0.17.3-26.2"
    );
    let linux = &manifest.platforms["linux-x86_64"];
    assert_eq!(linux.library, "lib/librikka.so.0");
    assert!(linux.launcher.is_none());
    assert!(linux.requires.contains(&Requirement::Glibc {
        version: "2.43".to_owned()
    }));
    let windows = &manifest.platforms["windows-x86_64"];
    assert_eq!(
        windows
            .launcher
            .as_ref()
            .map(|launcher| launcher.name.as_str()),
        Some("rikka-launcher-0.5.0-windows-x86_64.zip")
    );
}

#[test]
fn a_requirement_from_a_newer_release_is_unknown() {
    let mut manifest = published();
    manifest["platforms"]["linux-x86_64"]["requires"] =
        serde_json::json!([{"kind": "vulkan", "version": "1.4"}]);
    let manifest = Manifest::from_json(&serde_json::to_vec(&manifest).expect("serializes"))
        .expect("manifest parses");
    assert_eq!(
        manifest.platforms["linux-x86_64"].requires,
        [Requirement::Unknown]
    );
}

#[test]
fn names_and_paths_that_leave_their_folder_are_refused() {
    let cases: [(&str, &[&str], serde_json::Value); 5] = [
        (
            "client name",
            &["client", "name"],
            serde_json::json!("../rikka-client.jar"),
        ),
        (
            "hidden name",
            &["client", "name"],
            serde_json::json!(".bashrc"),
        ),
        (
            "digest",
            &["client", "sha256"],
            serde_json::json!("not-a-digest"),
        ),
        (
            "library",
            &["platforms", "linux-x86_64", "library"],
            serde_json::json!("../../lib/libc.so.6"),
        ),
        (
            "absolute library",
            &["platforms", "linux-x86_64", "library"],
            serde_json::json!("/usr/lib/librikka.so.0"),
        ),
    ];
    for (case, path, value) in cases {
        let mut manifest = published();
        let mut slot = &mut manifest;
        for key in path {
            slot = &mut slot[*key];
        }
        *slot = value;
        let parsed = Manifest::from_json(&serde_json::to_vec(&manifest).expect("serializes"));
        assert!(
            matches!(parsed, Err(Error::Manifest(_))),
            "{case}: {parsed:?}"
        );
    }
}
