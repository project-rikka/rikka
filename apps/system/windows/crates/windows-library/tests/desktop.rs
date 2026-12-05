use std::fs;
use std::path::Path;

use rikka_xdg::DesktopEntry;
use windows_library::{App, AppId, DesktopEntries, Kind};

use crate::support::{APP_ICO, data_path, host_app};

fn app(name: &str, kind: Kind) -> App {
    App {
        id: AppId::new("abc12345").unwrap(),
        kind,
        ..host_app(name)
    }
}

fn entries() -> (tempfile::TempDir, DesktopEntries) {
    let dir = tempfile::tempdir().unwrap();
    let entries = DesktopEntries::new(dir.path());
    (dir, entries)
}

fn parsed(entries: &DesktopEntries, app: &App) -> DesktopEntry {
    let path = entries.entry_path(&app.id);
    let text = fs::read_to_string(&path).unwrap();
    DesktopEntry::parse("test.desktop", &path, &text, &[]).unwrap()
}

#[test]
fn game_entry_is_written_with_its_icon() {
    let (dir, entries) = entries();
    let app = app("Half-Life", Kind::Game);
    let icon = data_path(APP_ICO);
    let path = entries.install(&app, Some(&icon)).unwrap();
    assert_eq!(
        path,
        dir.path()
            .join("applications/rikka-windows-abc12345.desktop")
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=Half-Life\n\
         Exec=rikka-windows --launch abc12345\n\
         TryExec=rikka-windows\n\
         Icon=rikka-windows-abc12345\n\
         Terminal=false\n\
         Categories=Game;\n"
    );
    let installed = dir
        .path()
        .join("icons/hicolor/256x256/apps/rikka-windows-abc12345.png");
    assert_eq!(entries.icon_path(&app.id), installed);
    assert_eq!(fs::read(installed).unwrap(), fs::read(icon).unwrap());
}

#[test]
fn application_entry_without_icon_uses_a_theme_icon() {
    let (_dir, entries) = entries();
    let app = app("Tool", Kind::Application);
    let path = entries.install(&app, None).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=Tool\n\
         Exec=rikka-windows --launch abc12345\n\
         TryExec=rikka-windows\n\
         Icon=application-x-executable\n\
         Terminal=false\n\
         Categories=Utility;\n"
    );
    let game = self::app("Game", Kind::Game);
    entries.install(&game, None).unwrap();
    assert_eq!(
        parsed(&entries, &game).icon.as_deref(),
        Some("applications-games")
    );
}

#[test]
fn awkward_text_is_escaped_and_reads_back() {
    let (_dir, entries) = entries();
    let entries = entries.with_program("/opt/Rikka Apps/$bin/rikka-windows");
    let app = app(" Foo\\Bar\tBaz 100%", Kind::Game);
    let path = entries.install(&app, None).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("Name=\\sFoo\\\\Bar\\tBaz 100%\n"), "{text}");
    assert!(
        text.contains("Exec=\"/opt/Rikka Apps/\\\\$bin/rikka-windows\" --launch abc12345\n"),
        "{text}"
    );
    assert!(
        text.contains("TryExec=/opt/Rikka Apps/$bin/rikka-windows\n"),
        "{text}"
    );
    let entry = parsed(&entries, &app);
    assert_eq!(entry.name, " Foo\\Bar\tBaz 100%");
    assert_eq!(
        entry.command().unwrap(),
        ["/opt/Rikka Apps/$bin/rikka-windows", "--launch", "abc12345"]
    );
}

#[test]
fn reinstall_updates_name_and_icon() {
    let (_dir, entries) = entries();
    let mut app = app("Before", Kind::Game);
    entries.install(&app, Some(&data_path(APP_ICO))).unwrap();
    app.name = "After".to_owned();
    entries.install(&app, None).unwrap();
    let entry = parsed(&entries, &app);
    assert_eq!(entry.name, "After");
    assert_eq!(entry.icon.as_deref(), Some("applications-games"));
    assert!(!entries.icon_path(&app.id).exists());
}

#[test]
fn remove_deletes_entry_and_icon() {
    let (_dir, entries) = entries();
    let app = app("Gone", Kind::Game);
    entries.install(&app, Some(&data_path(APP_ICO))).unwrap();
    entries.remove(&app.id).unwrap();
    assert!(!entries.entry_path(&app.id).exists());
    assert!(!entries.icon_path(&app.id).exists());
    entries.remove(&app.id).unwrap();
}

#[test]
fn missing_icon_file_is_an_error() {
    let (dir, entries) = entries();
    let app = app("Broken", Kind::Game);
    let result = entries.install(&app, Some(Path::new("/nonexistent/icon.png")));
    assert!(result.is_err());
    assert!(!entries.entry_path(&app.id).exists());
    drop(dir);
}

#[test]
fn percent_signs_are_doubled_in_exec() {
    let (_dir, entries) = entries();
    let entries = entries.with_program("/opt/50%/rikka-windows");
    let app = app("Percent", Kind::Game);
    let path = entries.install(&app, None).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("Exec=/opt/50%%/rikka-windows --launch abc12345\n"),
        "{text}"
    );
    assert_eq!(
        parsed(&entries, &app).command().unwrap(),
        ["/opt/50%/rikka-windows", "--launch", "abc12345"]
    );
}
