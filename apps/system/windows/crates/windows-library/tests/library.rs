use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use jiff::Timestamp;
use windows_library::{App, AppId, Error, Kind, Library, Origin, Target};
use windows_settings::{LaunchSettings, RunnerChoice};

use crate::support::{host_app, prefix_id};

fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::new(dir.path().join("windows"));
    (dir, library)
}

fn full_app() -> App {
    let mut settings = LaunchSettings {
        runner: RunnerChoice::Named("GE-Proton9-1".to_owned()),
        shader_async: true,
        ..LaunchSettings::default()
    };
    settings
        .environment
        .insert("MY_FLAG".to_owned(), "1".to_owned());
    App {
        kind: Kind::Application,
        arguments: vec!["-windowed".to_owned(), "a b".to_owned()],
        working_directory: Some("C:\\Games\\Foo".to_owned()),
        settings,
        icon: Some(PathBuf::from("/icons/foo.png")),
        last_played: Some("2026-12-05T10:20:30.123456789Z".parse().unwrap()),
        play_time: Duration::from_secs(3723),
        origin: Origin::Detected {
            shortcut: "C:\\ProgramData\\Foo.lnk".to_owned(),
        },
        ..App::new(
            "Foo",
            prefix_id("abc123"),
            Target::Prefix {
                windows_path: "C:\\Games\\Foo\\foo.exe".to_owned(),
            },
        )
    }
}

#[test]
fn missing_library_is_empty() {
    let (_dir, library) = library();
    assert!(library.list().unwrap().is_empty());
}

#[test]
fn app_round_trips_through_the_file() {
    let (_dir, library) = library();
    let app = full_app();
    library.add(app.clone()).unwrap();
    assert_eq!(library.get(&app.id).unwrap(), app);
    assert_eq!(library.list().unwrap(), [app]);
    let text = std::fs::read_to_string(library.path()).unwrap();
    assert!(
        text.contains("\"format\": \"rikka-windows-library\""),
        "{text}"
    );
    assert!(text.contains("\"version\": 1"), "{text}");
}

#[test]
fn list_is_sorted_by_name_without_case() {
    let (_dir, library) = library();
    for name in ["beta", "Alpha", "gamma", "Delta"] {
        library.add(host_app(name)).unwrap();
    }
    let names: Vec<_> = library
        .list()
        .unwrap()
        .into_iter()
        .map(|app| app.name)
        .collect();
    assert_eq!(names, ["Alpha", "beta", "Delta", "gamma"]);
}

#[test]
fn add_rejects_invalid_apps() {
    let (_dir, library) = library();
    let cases: Vec<(&str, App)> = vec![
        ("empty name", host_app("  ")),
        (
            "relative host path",
            App::new(
                "x",
                prefix_id("p"),
                Target::Host {
                    path: PathBuf::from("game.exe"),
                },
            ),
        ),
        (
            "not a windows path",
            App::new(
                "x",
                prefix_id("p"),
                Target::Prefix {
                    windows_path: "games\\game.exe".to_owned(),
                },
            ),
        ),
        ("managed variable", {
            let mut app = host_app("x");
            app.settings
                .environment
                .insert("PROTON_LOG".to_owned(), "1".to_owned());
            app
        }),
    ];
    for (name, app) in cases {
        let error = library.add(app).unwrap_err();
        let matched = matches!(
            (name, &error),
            ("empty name", Error::EmptyName)
                | ("relative host path", Error::RelativeHostPath { .. })
                | ("not a windows path", Error::NotWindowsPath(_))
                | ("managed variable", Error::Settings(_))
        );
        assert!(matched, "{name}: {error}");
    }
    assert!(library.list().unwrap().is_empty());
}

#[test]
fn add_rejects_duplicate_ids() {
    let (_dir, library) = library();
    let app = host_app("one");
    library.add(app.clone()).unwrap();
    assert!(matches!(library.add(app), Err(Error::Duplicate(_))));
}

#[test]
fn update_changes_one_app_and_keeps_its_id() {
    let (_dir, library) = library();
    let first = library.add(host_app("first")).unwrap();
    let second = library.add(host_app("second")).unwrap();
    let updated = library
        .update(&first.id, |app| {
            app.name = "renamed".to_owned();
            app.arguments.push("-x".to_owned());
        })
        .unwrap();
    assert_eq!(updated.name, "renamed");
    assert_eq!(library.get(&first.id).unwrap(), updated);
    assert_eq!(library.get(&second.id).unwrap(), second);
    let error = library
        .update(&first.id, |app| app.id = AppId::generate())
        .unwrap_err();
    assert!(matches!(error, Error::IdChanged(_)), "{error}");
    let error = library
        .update(&first.id, |app| app.name.clear())
        .unwrap_err();
    assert!(matches!(error, Error::EmptyName), "{error}");
    assert_eq!(library.get(&first.id).unwrap(), updated);
}

#[test]
fn missing_apps_are_not_found() {
    let (_dir, library) = library();
    let id = AppId::generate();
    assert!(matches!(library.get(&id), Err(Error::NotFound(_))));
    assert!(matches!(
        library.update(&id, |_| {}),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(library.remove(&id), Err(Error::NotFound(_))));
}

#[test]
fn remove_returns_the_app() {
    let (_dir, library) = library();
    let app = library.add(host_app("gone")).unwrap();
    library.add(host_app("kept")).unwrap();
    assert_eq!(library.remove(&app.id).unwrap(), app);
    let names: Vec<_> = library
        .list()
        .unwrap()
        .into_iter()
        .map(|app| app.name)
        .collect();
    assert_eq!(names, ["kept"]);
}

#[test]
fn apps_are_found_by_prefix_and_target() {
    let (_dir, library) = library();
    let shared = prefix_id("shared");
    let target = |path: &str| Target::Prefix {
        windows_path: path.to_owned(),
    };
    let one = library
        .add(App::new("one", shared.clone(), target("C:\\one.exe")))
        .unwrap();
    library
        .add(App::new("two", shared.clone(), target("C:\\two.exe")))
        .unwrap();
    library
        .add(App::new("other", prefix_id("alone"), target("C:\\one.exe")))
        .unwrap();
    let using: Vec<_> = library
        .using_prefix(&shared)
        .unwrap()
        .into_iter()
        .map(|app| app.name)
        .collect();
    assert_eq!(using, ["one", "two"]);
    assert_eq!(
        library.find(&shared, &target("C:\\one.exe")).unwrap(),
        Some(one)
    );
    assert_eq!(
        library.find(&shared, &target("C:\\none.exe")).unwrap(),
        None
    );
}

#[test]
fn finished_sessions_add_up() {
    let (_dir, library) = library();
    let app = library.add(host_app("played")).unwrap();
    let first: Timestamp = "2026-12-01T10:00:00Z".parse().unwrap();
    let second: Timestamp = "2026-12-02T10:00:00Z".parse().unwrap();
    library
        .finish_session(&app.id, first, Duration::from_secs(600))
        .unwrap();
    let updated = library
        .finish_session(&app.id, second, Duration::from_secs(90))
        .unwrap();
    assert_eq!(updated.last_played, Some(second));
    assert_eq!(updated.play_time, Duration::from_secs(690));
    assert_eq!(library.get(&app.id).unwrap(), updated);
}

#[test]
fn concurrent_updates_all_apply() {
    const THREADS: u64 = 8;
    const ROUNDS: u64 = 12;
    let (dir, library) = library();
    let app = library.add(host_app("busy")).unwrap();
    let handles: Vec<_> = (0..THREADS)
        .map(|worker| {
            let root = dir.path().join("windows");
            let id = app.id.clone();
            thread::spawn(move || {
                let library = Library::new(root);
                for round in 0..ROUNDS {
                    library
                        .finish_session(&id, Timestamp::now(), Duration::from_secs(1))
                        .unwrap();
                    library
                        .add(host_app(&format!("added {worker}-{round}")))
                        .unwrap();
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(
        library.get(&app.id).unwrap().play_time,
        Duration::from_secs(THREADS * ROUNDS)
    );
    assert_eq!(library.list().unwrap().len() as u64, 1 + THREADS * ROUNDS);
}

#[test]
fn foreign_file_is_refused() {
    let (_dir, library) = library();
    std::fs::create_dir_all(library.root()).unwrap();
    std::fs::write(
        library.path(),
        "{\"format\": \"other\", \"version\": 1, \"content\": {}}",
    )
    .unwrap();
    assert!(matches!(library.list(), Err(Error::File(_))));
    assert!(matches!(library.add(host_app("x")), Err(Error::File(_))));
}

#[test]
fn app_ids_are_validated() {
    for valid in ["a", "abc123", "0000000000000000000000000000000z"] {
        assert_eq!(AppId::new(valid).unwrap().as_str(), valid);
    }
    for invalid in [
        "",
        "Upper",
        "with space",
        "dash-ed",
        "../etc",
        "a/b",
        "ünï",
        "012345678901234567890123456789012",
    ] {
        assert!(
            matches!(AppId::new(invalid), Err(Error::InvalidId(_))),
            "{invalid}"
        );
    }
    let generated = AppId::generate();
    assert_eq!(AppId::new(generated.as_str()).unwrap(), generated);
    assert_ne!(AppId::generate(), AppId::generate());
}
