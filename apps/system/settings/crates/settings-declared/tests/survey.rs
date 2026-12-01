use rikka_settings::{Scope, Source, Value};

use crate::support::{Folders, id, put};

#[test]
fn changes_are_what_the_user_holds_apart_from_the_configuration() {
    let folders = Folders::new();
    put(
        folders.machine.path(),
        "rikka.windows",
        "layout = \"tiling\"\ngap = 4\n",
    );
    put(
        folders.user.path(),
        "rikka.windows",
        "layout = \"floating\"\ngap = 4\nrecent = [\"a\"]\n",
    );
    let survey = folders.survey();

    let changed: Vec<&str> = survey
        .changed()
        .map(|setting| setting.id.name.as_str())
        .collect();
    assert_eq!(
        changed,
        ["layout"],
        "a value equal to the configuration is no change, and state is never offered"
    );
    let layout = survey.find(&id("rikka.windows", "layout")).unwrap();
    assert_eq!(layout.beneath, Value::String("tiling".to_owned()));
    assert_eq!(layout.beneath_source, Source::Declared(Scope::Machine));
}

#[test]
fn locked_settings_are_never_changed() {
    let folders = Folders::new();
    put(
        &folders.person.path().join("locked"),
        "rikka.windows",
        "gap = 16\n",
    );
    put(folders.user.path(), "rikka.windows", "gap = 2\n");
    let survey = folders.survey();

    let gap = survey.find(&id("rikka.windows", "gap")).unwrap();
    assert!(gap.is_locked());
    assert!(!gap.is_changed());
}

#[test]
fn instanced_settings_come_from_the_instances_their_files_name() {
    let folders = Folders::new();
    put(
        folders.person.path(),
        "rikka.displays",
        "dell-u2720q-1a2b-scale = 1.5\n",
    );
    put(
        folders.user.path(),
        "rikka.displays",
        "dell-u2720q-1a2b-scale = 2.0\nlg-27gp850-scale = 1.25\n",
    );
    let survey = folders.survey();

    let mut changed: Vec<(Option<&str>, &str)> = survey
        .changed()
        .map(|setting| (setting.instance.as_deref(), setting.key.as_str()))
        .collect();
    changed.sort_unstable();
    assert_eq!(
        changed,
        [
            (Some("dell-u2720q-1a2b"), "scale"),
            (Some("lg-27gp850"), "scale")
        ]
    );
    let dell = survey
        .find(&id("rikka.displays", "dell-u2720q-1a2b-scale"))
        .unwrap();
    assert_eq!(dell.beneath, Value::Float(1.5));
}
