use windows_runtime::{Error, RuntimeId, RuntimeVersion};
use windows_vdf::ToolManifest;

fn manifest(app_id: Option<u32>) -> ToolManifest {
    let required = app_id.map_or(String::new(), |id| {
        format!("\"require_tool_appid\" \"{id}\"")
    });
    format!("\"manifest\" {{ \"version\" \"2\" \"commandline\" \"/proton %verb%\" {required} }}")
        .parse()
        .expect("manifest parses")
}

#[test]
fn runner_manifest_selects_runtime() {
    let cases = [
        (Some(1_628_350), Some(RuntimeId::Sniper)),
        (Some(4_183_110), Some(RuntimeId::SteamRt4)),
        (None, None),
    ];

    for (app_id, expected) in cases {
        assert_eq!(
            RuntimeId::required_by(&manifest(app_id)).expect("known runtime"),
            expected
        );
    }
    assert!(matches!(
        RuntimeId::required_by(&manifest(Some(1_391_110))),
        Err(Error::UnknownAppId(1_391_110))
    ));
    assert_eq!(RuntimeId::SteamRt4.app_id(), 4_183_110);
    assert_eq!(RuntimeId::from_app_id(1_628_350), Some(RuntimeId::Sniper));
}

#[test]
fn runtime_versions_compare_numerically() {
    let version = |text: &str| text.parse::<RuntimeVersion>().expect("valid version");

    assert!(version("3.0.20261110.268881") > version("3.0.20261021.266025"));
    assert!(version("4.0.1") > version("3.99.9"));
    assert!(version("3.0.10") > version("3.0.9"));
    for invalid in ["", "3.0.x", "3..0", "latest"] {
        assert!(
            matches!(
                invalid.parse::<RuntimeVersion>(),
                Err(Error::InvalidVersion(_))
            ),
            "{invalid:?}"
        );
    }
}
