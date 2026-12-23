use std::path::Path;

use cargo_rikka::Place;

fn place(environment: Option<&str>, own: Option<&str>, main: Option<&str>) -> Place {
    let folders = [tempfile::tempdir(), tempfile::tempdir()]
        .map(|folder| folder.expect("a scratch folder is made"));
    for (folder, text) in folders.iter().zip([own, main]) {
        if let Some(text) = text {
            std::fs::write(folder.path().join(".env"), text).expect("the secrets are written");
        }
    }
    let paths: Vec<&Path> = folders.iter().map(tempfile::TempDir::path).collect();
    Place::choose(environment, &paths).expect("the secrets are read")
}

#[test]
fn the_nearest_buildbuddy_key_decides_where_steps_run() {
    const EMPTY: &str = "BUILDBUDDY_API_KEY=\n";
    const MAIN: &str = "OTHER=1\nBUILDBUDDY_API_KEY=\"main\"\n";
    let remote = |key: &str| Place::Remote(key.into());
    let cases = [
        (None, None, None, Place::Local),
        (None, None, Some("OTHER=1\n"), Place::Local),
        (None, None, Some(EMPTY), Place::Local),
        (None, None, Some(MAIN), remote("main")),
        (None, Some("OTHER=1\n"), Some(MAIN), remote("main")),
        (
            None,
            Some("BUILDBUDDY_API_KEY=own"),
            Some(MAIN),
            remote("own"),
        ),
        (None, Some(EMPTY), Some(MAIN), Place::Local),
        (Some("shell"), Some(EMPTY), Some(MAIN), remote("shell")),
        (Some(""), None, Some(MAIN), Place::Local),
    ];
    for (environment, own, main, expected) in cases {
        assert_eq!(
            place(environment, own, main),
            expected,
            "{environment:?} over {own:?} over {main:?}"
        );
    }
}
