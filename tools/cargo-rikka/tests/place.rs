use std::path::Path;

use cargo_rikka::Place;

fn place(settings: Option<&str>, main: Option<&str>) -> Option<Place> {
    let folders = [tempfile::tempdir(), tempfile::tempdir()]
        .map(|folder| folder.expect("a scratch folder is made"));
    for (folder, text) in folders.iter().zip([settings, main]) {
        if let Some(text) = text {
            std::fs::write(folder.path().join("rikka-build.toml"), text)
                .expect("the settings are written");
        }
    }
    let paths: Vec<&Path> = folders.iter().map(tempfile::TempDir::path).collect();
    Place::read(&paths).ok()
}

#[test]
fn builds_are_local_until_the_settings_say_otherwise() {
    const ON: &str = "[remote]\nenabled = true\n";
    let cases = [
        (None, None, Some(Place::Local)),
        (Some(""), None, Some(Place::Local)),
        (
            Some("[remote]\nenabled = true\njobs = 80\n"),
            None,
            Some(Place::Remote { jobs: 80 }),
        ),
        (None, Some(ON), Some(Place::Remote { jobs: 240 })),
        (
            Some("[remote]\nenabled = false\n"),
            Some(ON),
            Some(Place::Local),
        ),
        (Some("[remote]\nenabeld = true\n"), None, None),
    ];
    for (own, main, expected) in cases {
        assert_eq!(place(own, main), expected, "{own:?} over {main:?}");
    }
}
