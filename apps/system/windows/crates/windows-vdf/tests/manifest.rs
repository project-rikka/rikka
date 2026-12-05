use std::ffi::OsString;
use std::path::Path;

use windows_vdf::{CommandLine, CompatibilityTool, ManifestError, ToolManifest, Verb};

const PROTON: &str = "\"manifest\"\n{\n  \"version\" \"2\"\n  \"commandline\" \"/proton %verb%\"\n  \"require_tool_appid\" \"4183110\"\n  \"use_sessions\" \"1\"\n  \"compatmanager_layer_name\" \"proton\"\n}\n";

const RUNTIME: &str = "\"manifest\"\n{\n  \"version\" \"2\"\n  \"commandline\" \"/_v2-entry-point --verb=%verb% --\"\n  \"unlisted\" \"1\"\n}\n";

#[test]
fn proton_manifest_is_typed() {
    let manifest: ToolManifest = PROTON.parse().expect("manifest parses");

    assert_eq!(manifest.version, 2);
    assert_eq!(manifest.require_tool_appid, Some(4_183_110));
    assert!(manifest.use_sessions);
    assert!(!manifest.unlisted);
    assert_eq!(manifest.compatmanager_layer_name.as_deref(), Some("proton"));
    assert_eq!(manifest.commandline.program(), Path::new("proton"));
    assert_eq!(
        manifest
            .commandline
            .argv(Path::new("/tools/GE"), Verb::WaitForExitAndRun),
        [
            OsString::from("/tools/GE/proton"),
            OsString::from("waitforexitandrun")
        ]
    );
}

#[test]
fn runtime_entry_point_expands_verb() {
    let manifest: ToolManifest = RUNTIME.parse().expect("manifest parses");

    assert!(manifest.unlisted);
    assert_eq!(manifest.require_tool_appid, None);
    assert_eq!(
        manifest
            .commandline
            .argv(Path::new("/runtimes/sniper"), Verb::Run),
        ["/runtimes/sniper/_v2-entry-point", "--verb=run", "--"].map(OsString::from)
    );
}

#[test]
fn invalid_manifests_are_rejected() {
    let cases = [
        ("\"other\" { }", ManifestError::Missing("manifest")),
        (
            "\"manifest\" { \"commandline\" \"/proton\" }",
            ManifestError::Missing("version"),
        ),
        (
            "\"manifest\" { \"version\" \"2\" }",
            ManifestError::Missing("commandline"),
        ),
        (
            "\"manifest\" { \"version\" \"2\" \"commandline\" \"/proton\" \"require_tool_appid\" \"sniper\" }",
            ManifestError::Invalid {
                key: "require_tool_appid",
                value: "sniper".to_owned(),
            },
        ),
        (
            "\"manifest\" { \"version\" \"2\" \"commandline\" \"/proton\" \"use_sessions\" \"yes\" }",
            ManifestError::Invalid {
                key: "use_sessions",
                value: "yes".to_owned(),
            },
        ),
    ];

    for (text, expected) in cases {
        assert_eq!(text.parse::<ToolManifest>(), Err(expected), "{text}");
    }
}

#[test]
fn command_lines_stay_inside_the_tool() {
    for text in ["proton %verb%", "/../proton", "/", "/proton %command%", ""] {
        assert!(text.parse::<CommandLine>().is_err(), "{text:?}");
    }
}

#[test]
fn compatibility_tools_list_display_names() {
    let text = std::fs::read_to_string(
        "apps/system/windows/crates/windows-vdf/tests/data/compatibilitytool.vdf",
    )
    .expect("fixture is readable");

    assert_eq!(
        CompatibilityTool::parse_list(&text),
        Ok(vec![CompatibilityTool {
            name: "proton-EM-10.0-37-HDR-proton".to_owned(),
            display_name: Some("proton-EM-10.0-37-HDR".to_owned()),
        }])
    );
}
