use std::thread;

use windows_library::{Error, PreferenceStore, Preferences, PrefixPolicy, Target};
use windows_settings::{LaunchSettings, RunnerChoice};

use crate::support::prefix_id;

fn store() -> (tempfile::TempDir, PreferenceStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = PreferenceStore::new(dir.path().join("windows"));
    (dir, store)
}

#[test]
fn missing_file_loads_defaults() {
    let (_dir, store) = store();
    let preferences = store.load().unwrap();
    assert_eq!(preferences, Preferences::default());
    assert_eq!(preferences.prefix, PrefixPolicy::Own);
    assert!(preferences.desktop_entries);
}

#[test]
fn preferences_round_trip() {
    let (_dir, store) = store();
    let mut launch = LaunchSettings {
        runner: RunnerChoice::Named("GE-Proton9-1".to_owned()),
        shader_async: true,
        ..LaunchSettings::default()
    };
    launch
        .environment
        .insert("MY_FLAG".to_owned(), "1".to_owned());
    let preferences = Preferences {
        launch,
        prefix: PrefixPolicy::Shared {
            prefix: prefix_id("shared1"),
        },
        desktop_entries: false,
    };
    store.save(&preferences).unwrap();
    assert_eq!(store.load().unwrap(), preferences);
    let text = std::fs::read_to_string(store.path()).unwrap();
    assert!(
        text.contains("\"format\": \"rikka-windows-preferences\""),
        "{text}"
    );
}

#[test]
fn new_apps_copy_the_template() {
    let preferences = Preferences {
        launch: LaunchSettings {
            shader_async: true,
            ..LaunchSettings::default()
        },
        ..Preferences::default()
    };
    let app = preferences.new_app(
        "Foo",
        prefix_id("p"),
        Target::Host {
            path: "/foo.exe".into(),
        },
    );
    assert_eq!(app.settings, preferences.launch);
    assert_eq!(app.name, "Foo");
}

#[test]
fn invalid_launch_settings_are_refused() {
    let (_dir, store) = store();
    let mut preferences = Preferences::default();
    preferences
        .launch
        .environment
        .insert("WINEPREFIX".to_owned(), "/x".to_owned());
    assert!(matches!(store.save(&preferences), Err(Error::Settings(_))));
    let error = store
        .update(|preferences| {
            preferences
                .launch
                .environment
                .insert("1BAD".to_owned(), String::new());
        })
        .unwrap_err();
    assert!(matches!(error, Error::Settings(_)), "{error}");
    assert_eq!(store.load().unwrap(), Preferences::default());
}

#[test]
fn concurrent_updates_all_apply() {
    const THREADS: usize = 6;
    let (dir, store) = store();
    let handles: Vec<_> = (0..THREADS)
        .map(|worker| {
            let root = dir.path().join("windows");
            thread::spawn(move || {
                PreferenceStore::new(root)
                    .update(|preferences| {
                        preferences
                            .launch
                            .environment
                            .insert(format!("WORKER_{worker}"), "1".to_owned());
                    })
                    .unwrap();
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(store.load().unwrap().launch.environment.len(), THREADS);
}
