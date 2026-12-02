use std::path::Path;

use ade_memory::Memories;

fn project() -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("a temporary folder");
    std::fs::create_dir_all(folder.path().join(".rikka/memory")).expect("made");
    folder
}

fn note(root: &Path, name: &str, text: &str) {
    std::fs::write(root.join(".rikka/memory").join(name), text).expect("failed to write note");
}

fn described(title: &str, description: &str, about: Option<&str>) -> String {
    let about = about.map_or_else(String::new, |about| format!("about: {about}\n"));
    format!("---\ntitle: {title}\ndescription: {description}\n{about}---\n\nBody.\n")
}

#[test]
fn index_and_non_markdown_are_not_notes() {
    let folder = project();
    note(
        folder.path(),
        "a-note.md",
        &described("A note", "A line.", None),
    );
    std::fs::write(
        Memories::index(Some(folder.path())).expect("a project has an index"),
        "# Project memory\n",
    )
    .expect("failed to write note");
    note(folder.path(), "README", "Not a note.\n");
    note(folder.path(), ".draft.md", "Not a note either.\n");

    let memories = Memories::find(Some(folder.path()));

    assert_eq!(memories.all().len(), 1);
    assert_eq!(memories.all()[0].name(), "a-note");
    assert!(
        memories.diagnostics().is_empty(),
        "{:?}",
        memories.diagnostics()
    );
}

#[test]
fn rejects_about_outside_project() {
    let folder = project();
    note(
        folder.path(),
        "elsewhere.md",
        &described("Elsewhere", "Somewhere else.", Some("../other")),
    );

    let memories = Memories::find(Some(folder.path()));

    assert_eq!(memories.all().len(), 1);
    assert!(memories.all()[0].about().is_none());
    assert!(
        !memories.render().contains("../other"),
        "{}",
        memories.render()
    );
}
