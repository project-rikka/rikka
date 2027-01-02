use std::fs;
use std::path::Path;

use rikka_nt_home::{Bases, Error, Home, OlderWindows, ProgramSettings};

use crate::support::{Place, put};

#[test]
fn drive_c_lies_over_the_installed_windows() {
    let place = Place::new();
    let drive = place.installation().drive();
    let program = drive.host_path("c:\\WINDOWS\\system32\\CMD.EXE");
    let program = program.expect("a path");
    assert_eq!(fs::read(&program).expect("the program of the base"), b"MZ");
    assert_eq!(
        drive.windows_path(&program),
        "C:\\Windows\\System32\\cmd.exe"
    );
    let own = drive.host_path("C:\\Games\\new.exe").expect("a path");
    assert_eq!(own, drive.folder().join("Games/new.exe"));
    let outside = drive.host_path("Z:\\etc").expect("a path");
    assert_eq!(outside, Path::new("/etc"));
    assert_eq!(drive.windows_path(&outside), "Z:\\etc");
}

#[test]
fn nothing_begins_without_an_installed_windows() {
    let folder = tempfile::tempdir().expect("a folder");
    let bases = Bases::new(folder.path().join("bases"));
    let home = Home::new(folder.path().join("home"), [bases]);
    assert!(home.read().expect("nothing is no failure").base.is_none());
    assert!(matches!(home.begin(), Err(Error::NotInstalled)));
}

#[test]
fn windows_of_older_installations_lack_files() {
    let place = Place::new();
    let installation = place.installation();
    let incomplete = || place.home.incomplete_base().expect("the bases are read");
    assert_eq!(incomplete(), None);
    let base = installation.base.expect("there is a base");
    fs::remove_file(base.folder.join("contents.json")).expect("it looks older");
    assert_eq!(incomplete().expect("files are missing").id, base.id);
    place.home.begin().expect("programs still run");
}

#[test]
fn resetting_forgets_files_and_keeps_choices() {
    let place = Place::new();
    let installation = place.installation();
    put(installation.drive_folder().join("Games"), "a.exe", b"MZ");
    put(installation.removed().join("Windows"), "gone.dll", b"");
    place
        .home
        .update(|config| {
            config.is_ready = true;
            config.settings.scale = Some(150);
            config.add_program("Own", "C:\\Games\\a.exe".to_owned(), String::new());
            config.add_program("Other", "Z:\\games\\b.exe".to_owned(), String::new());
        })
        .expect("a change");
    let installation = place.home.reset().expect("a reset");
    assert!(!installation.drive_folder().join("Games").exists());
    assert!(!installation.removed().exists());
    let config = &installation.config;
    assert!(!config.is_ready);
    assert_eq!(config.settings.scale, Some(150));
    let names: Vec<_> = config.programs.iter().map(|known| &known.name).collect();
    assert_eq!(names, ["Other"]);
}

#[test]
fn running_programs_keep_their_files() {
    let place = Place::new();
    let installation = place.installation();
    let presence = fs::File::create(installation.drive_folder().join("registry.users"));
    let presence = presence.expect("a file");
    presence.lock_shared().expect("a lock");
    assert!(installation.is_running());
    assert!(matches!(place.home.reset(), Err(Error::Running)));
    drop(presence);
    assert!(!installation.is_running());
}

#[test]
fn programs_have_settings_of_their_own() {
    let place = Place::new();
    let installation = place
        .home
        .update(|config| {
            config.settings.frame_limit = Some(60);
            config.settings.compatibility = Some(OlderWindows::Seven);
            let id = config.add_program("Game", "C:\\Game.exe".to_owned(), String::new());
            config.program_mut(&id).expect("the program").settings = ProgramSettings {
                frame_limit: Some(0),
                hdr: Some(false),
                ..ProgramSettings::default()
            };
        })
        .expect("a change");
    let config = installation.config;
    assert_eq!(config.settings_of("C:\\Other.exe"), None);
    let own = config.settings_of("c:\\game.EXE").expect("its settings");
    let settings = config.settings.with(own);
    assert_eq!(settings.frame_limit, None);
    assert_eq!(settings.compatibility, Some(OlderWindows::Seven));
    assert!(!settings.hdr);
    assert!(config.settings.hdr);
}

#[test]
fn choices_that_are_no_longer_offered_are_ignored() {
    let place = Place::new();
    let installation = place
        .home
        .update(|config| {
            config.settings.scale = Some(150);
            let id = config.add_program("Game", "C:\\Game.exe".to_owned(), String::new());
            config.program_mut(&id).expect("the program").settings.hdr = Some(false);
        })
        .expect("a change");
    let file = place.home.folder().join("windows.json");
    let mut written = fs::read_to_string(&file).expect("the choices");
    for known in ["\"scale\": 150", "\"hdr\": false"] {
        assert_eq!(written.matches(known).count(), 1, "{known}");
        written = written.replace(known, &format!("\"performance_mode\": true, {known}"));
    }
    fs::write(&file, written).expect("older choices");
    let read = place.home.read().expect("the choices are read");
    assert_eq!(read.config, installation.config);
}
