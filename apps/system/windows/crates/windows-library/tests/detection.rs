use std::fs;

use windows_library::{Candidate, IconSource, Origin, Rejection, Snapshot, Target};
use windows_settings::LaunchSettings;

use crate::support::{APP_EXE, Fixture, Link, Place, fixture_bytes, prefix_id};

const FOO: &str = "C:\\Program Files\\Foo\\foo.exe";

fn detect(fixture: &Fixture) -> windows_library::Detection {
    Snapshot::take(&fixture.prefix)
        .unwrap()
        .detect(&fixture.prefix)
}

fn only_candidate(fixture: &Fixture) -> Candidate {
    let mut detection = detect(fixture);
    assert!(detection.skipped.is_empty(), "{:?}", detection.skipped);
    assert_eq!(detection.candidates.len(), 1);
    detection.candidates.remove(0)
}

#[test]
fn start_menu_shortcut_becomes_a_candidate() {
    let fixture = Fixture::new();
    let exe = fixture.install(FOO);
    let link = fixture.shortcut(
        Place::CommonStartMenu,
        "Foo Studio/Foo.lnk",
        &Link::to(FOO)
            .arguments(r#"-windowed "-title=A B""#)
            .working_directory("C:\\Program Files\\Foo"),
    );
    let candidate = only_candidate(&fixture);
    assert_eq!(
        candidate,
        Candidate {
            name: "Foo".to_owned(),
            target: Target::Prefix {
                windows_path: FOO.to_owned()
            },
            arguments: vec!["-windowed".to_owned(), "-title=A B".to_owned()],
            working_directory: Some("C:\\Program Files\\Foo".to_owned()),
            icon_source: Some(IconSource::new(exe)),
            shortcut: fixture.windows_label(&link),
        }
    );
    assert_eq!(
        candidate.shortcut,
        "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Foo Studio\\Foo.lnk"
    );
}

#[test]
fn shortcut_icon_location_is_preferred() {
    let fixture = Fixture::new();
    fixture.install(FOO);
    let icon = fixture.write_file("C:\\Program Files\\Foo\\foo.ico", b"icon");
    fixture.shortcut(
        Place::UserDesktop,
        "Foo.lnk",
        &Link::to(FOO).icon("%ProgramFiles%\\Foo\\foo.ico", 3),
    );
    assert_eq!(
        only_candidate(&fixture).icon_source,
        Some(IconSource {
            path: icon,
            index: 3
        })
    );
}

#[test]
fn missing_icon_location_falls_back_to_the_executable() {
    let fixture = Fixture::new();
    let exe = fixture.install(FOO);
    fixture.shortcut(
        Place::UserDesktop,
        "Foo.lnk",
        &Link::to(FOO).icon("C:\\Program Files\\Foo\\gone.ico", 0),
    );
    assert_eq!(
        only_candidate(&fixture).icon_source,
        Some(IconSource::new(exe))
    );
}

#[test]
fn environment_variables_resolve_inside_the_prefix() {
    let cases = [
        (
            "%ProgramFiles%\\Foo\\foo.exe",
            "C:\\Program Files\\Foo\\foo.exe",
        ),
        (
            "%programfiles%\\Foo\\foo.exe",
            "C:\\Program Files\\Foo\\foo.exe",
        ),
        (
            "%ProgramFiles(x86)%\\Foo\\foo.exe",
            "C:\\Program Files (x86)\\Foo\\foo.exe",
        ),
        ("%SystemDrive%\\Games\\foo.exe", "C:\\Games\\foo.exe"),
        (
            "%ProgramData%\\Foo\\foo.exe",
            "C:\\ProgramData\\Foo\\foo.exe",
        ),
        (
            "%APPDATA%\\Foo\\foo.exe",
            "C:\\users\\steamuser\\AppData\\Roaming\\Foo\\foo.exe",
        ),
        (
            "%LOCALAPPDATA%\\Programs\\Foo\\foo.exe",
            "C:\\users\\steamuser\\AppData\\Local\\Programs\\Foo\\foo.exe",
        ),
        (
            "%USERPROFILE%\\Games\\foo.exe",
            "C:\\users\\steamuser\\Games\\foo.exe",
        ),
        (
            "%PUBLIC%\\Games\\foo.exe",
            "C:\\users\\Public\\Games\\foo.exe",
        ),
        ("c:/Games/foo.exe", "C:\\Games\\foo.exe"),
    ];
    for (written, expected) in cases {
        let fixture = Fixture::new();
        fixture.install(expected);
        fixture.shortcut(Place::CommonStartMenu, "Foo.lnk", &Link::to(written));
        assert_eq!(
            only_candidate(&fixture).target,
            Target::Prefix {
                windows_path: expected.to_owned()
            },
            "{written}"
        );
    }
}

#[test]
fn target_casing_follows_the_files_on_disk() {
    let fixture = Fixture::new();
    fixture.install(FOO);
    fixture.shortcut(
        Place::CommonStartMenu,
        "Foo.lnk",
        &Link::to("c:\\PROGRAM FILES\\foo\\FOO.EXE"),
    );
    assert_eq!(
        only_candidate(&fixture).target,
        Target::Prefix {
            windows_path: FOO.to_owned()
        }
    );
}

#[test]
fn targets_outside_the_prefix_are_host_targets() {
    let fixture = Fixture::new();
    let games = fixture.dir.path().join("games");
    fs::create_dir_all(&games).unwrap();
    let host_exe = games.join("game.exe");
    fs::write(&host_exe, fixture_bytes(APP_EXE)).unwrap();
    let host_exe = host_exe.canonicalize().unwrap();
    let through_z = format!("Z:{}", host_exe.display().to_string().replace('/', "\\"));
    fixture.shortcut(Place::UserDesktop, "Host Game.lnk", &Link::to(&through_z));
    let candidate = only_candidate(&fixture);
    assert_eq!(candidate.target, Target::Host { path: host_exe });
    assert_eq!(candidate.name, "Host Game");
}

#[test]
fn prefix_files_reached_through_the_z_drive_stay_prefix_targets() {
    let fixture = Fixture::new();
    let exe = fixture.install(FOO).canonicalize().unwrap();
    let through_z = format!("Z:{}", exe.display().to_string().replace('/', "\\"));
    fixture.shortcut(Place::UserDesktop, "Foo.lnk", &Link::to(&through_z));
    assert_eq!(
        only_candidate(&fixture).target,
        Target::Prefix {
            windows_path: FOO.to_owned()
        }
    );
}

#[test]
fn working_directory_with_unknown_variables_is_dropped() {
    let fixture = Fixture::new();
    fixture.install(FOO);
    fixture.shortcut(
        Place::CommonStartMenu,
        "Foo.lnk",
        &Link::to(FOO).working_directory("%UNKNOWN%\\Foo"),
    );
    assert_eq!(only_candidate(&fixture).working_directory, None);
}

#[test]
fn arguments_follow_windows_command_line_rules() {
    let cases: [(&str, Vec<&str>); 8] = [
        ("", vec![]),
        ("   ", vec![]),
        ("-a  -b", vec!["-a", "-b"]),
        (r#"-a "b c" d"#, vec!["-a", "b c", "d"]),
        (r#"a\\b c\d"#, vec![r"a\\b", r"c\d"]),
        (r#""e\"f" g"#, vec![r#"e"f"#, "g"]),
        (r#""C:\Games\" x"#, vec![r#"C:\Games" x"#]),
        (r#"a"" """#, vec!["a", ""]),
    ];
    for (line, expected) in cases {
        let fixture = Fixture::new();
        fixture.install(FOO);
        fixture.shortcut(
            Place::CommonStartMenu,
            "Foo.lnk",
            &Link::to(FOO).arguments(line),
        );
        let candidate = only_candidate(&fixture);
        let expected: Vec<String> = expected.into_iter().map(str::to_owned).collect();
        assert_eq!(candidate.arguments, expected, "{line:?}");
    }
}

#[test]
fn names_come_from_the_shortcut_then_folder_then_product() {
    let cases = [
        ("Foo.lnk", "Foo"),
        ("Foo Deluxe Edition.lnk", "Foo Deluxe Edition"),
        ("Play.lnk", "Fixture Product"),
        ("Launcher.lnk", "Fixture Product"),
        ("Foo Studio/Play.lnk", "Foo Studio"),
        ("Foo Studio/Foo.lnk", "Foo"),
        ("...lnk", "Fixture Product"),
    ];
    for (relative, expected) in cases {
        let fixture = Fixture::new();
        fixture.install(FOO);
        fixture.shortcut(Place::CommonStartMenu, relative, &Link::to(FOO));
        assert_eq!(only_candidate(&fixture).name, expected, "{relative}");
    }
}

#[test]
fn name_falls_back_to_the_executable_name() {
    let fixture = Fixture::new();
    fixture.write_file("C:\\Games\\Plain\\plain.exe", b"not a PE image");
    fixture.shortcut(
        Place::CommonStartMenu,
        "Play.lnk",
        &Link::to("C:\\Games\\Plain\\plain.exe"),
    );
    assert_eq!(only_candidate(&fixture).name, "plain");
}

#[test]
fn candidates_follow_the_place_order_and_drop_duplicates() {
    let fixture = Fixture::new();
    fixture.install(FOO);
    fixture.install("C:\\Games\\Other\\other.exe");
    fixture.shortcut(Place::UserDesktop, "Foo on desktop.lnk", &Link::to(FOO));
    fixture.shortcut(
        Place::PublicDesktop,
        "Other.lnk",
        &Link::to("C:\\Games\\Other\\other.exe"),
    );
    let start_menu = fixture.shortcut(Place::CommonStartMenu, "Foo.lnk", &Link::to(FOO));
    let windowed = fixture.shortcut(
        Place::UserStartMenu,
        "Foo Windowed.lnk",
        &Link::to(FOO).arguments("-windowed"),
    );
    let detection = detect(&fixture);
    let names: Vec<_> = detection
        .candidates
        .iter()
        .map(|candidate| candidate.name.as_str())
        .collect();
    assert_eq!(names, ["Foo", "Foo Windowed", "Other"]);
    assert_eq!(
        detection.candidates[0].shortcut,
        fixture.windows_label(&start_menu)
    );
    assert_eq!(
        detection.candidates[1].shortcut,
        fixture.windows_label(&windowed)
    );
    assert_eq!(detection.skipped.len(), 1);
    assert_eq!(detection.skipped[0].rejection, Rejection::Duplicate);
    assert!(
        detection.skipped[0]
            .shortcut
            .ends_with("Foo on desktop.lnk")
    );
}

#[test]
fn candidate_becomes_a_detected_app() {
    let fixture = Fixture::new();
    fixture.install(FOO);
    let link = fixture.shortcut(
        Place::CommonStartMenu,
        "Foo.lnk",
        &Link::to(FOO)
            .arguments("-x")
            .working_directory("C:\\Program Files\\Foo"),
    );
    let settings = LaunchSettings {
        shader_async: true,
        ..LaunchSettings::default()
    };
    let app = only_candidate(&fixture).into_app(prefix_id("pfx"), settings.clone());
    assert_eq!(app.name, "Foo");
    assert_eq!(app.prefix, prefix_id("pfx"));
    assert_eq!(app.arguments, ["-x"]);
    assert_eq!(
        app.working_directory.as_deref(),
        Some("C:\\Program Files\\Foo")
    );
    assert_eq!(app.settings, settings);
    assert_eq!(
        app.origin,
        Origin::Detected {
            shortcut: fixture.windows_label(&link)
        }
    );
    app.validate().unwrap();
}

#[test]
fn opened_shortcut_becomes_a_candidate_or_a_rejection() {
    let fixture = Fixture::new();
    fixture.install(FOO);
    let link = fixture.shortcut(
        Place::UserDesktop,
        "Foo Studio/Foo.lnk",
        &Link::to(FOO).arguments("-x"),
    );
    let candidate = Candidate::from_shortcut(&fixture.prefix, &link).unwrap();
    assert_eq!(candidate.name, "Foo");
    assert_eq!(
        candidate.target,
        Target::Prefix {
            windows_path: FOO.to_owned()
        }
    );
    assert_eq!(candidate.arguments, ["-x"]);
    let gone = fixture.shortcut(
        Place::UserDesktop,
        "Gone.lnk",
        &Link::to("C:\\Program Files\\Gone\\gone.exe"),
    );
    assert_eq!(
        Candidate::from_shortcut(&fixture.prefix, &gone),
        Err(Rejection::Missing)
    );
}
