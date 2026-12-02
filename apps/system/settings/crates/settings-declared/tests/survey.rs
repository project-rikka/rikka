use crate::support::{Folders, id, put};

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
