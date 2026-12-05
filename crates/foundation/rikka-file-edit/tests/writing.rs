use rikka_file_edit::{Edit, Files};

use crate::support::Project;

#[test]
fn write_creates_parents_and_keeps_line_endings() {
    let project = Project::open();

    let wrote = project
        .files
        .write("src/deep/new.rs", "a\nb\n")
        .expect("written");
    assert_eq!(project.read_file("src/deep/new.rs"), "a\nb\n");
    assert_eq!((wrote.lines, wrote.created), (2, true));

    project.write_file("windows.txt", "one\r\n");
    let wrote = project
        .files
        .write("windows.txt", "two\nthree\n")
        .expect("written");
    assert_eq!(project.read_file("windows.txt"), "two\r\nthree\r\n");
    assert!(!wrote.created);
}

#[test]
fn rejects_paths_outside_workspace() {
    let project = Project::open();
    let elsewhere = tempfile::tempdir().expect("somewhere else");
    std::os::unix::fs::symlink(elsewhere.path(), project.folder.path().join("away"))
        .expect("the link is made");
    std::fs::create_dir(project.folder.path().join("src")).expect("the folder is made");

    assert!(
        project
            .edit("../escaped.rs", vec![Edit::new("a", "b")])
            .is_err()
    );
    assert!(project.files.write("../escaped.rs", "x").is_err());
    assert!(project.files.write("/etc/escaped.rs", "x").is_err());
    assert!(project.files.write("away/file.rs", "x").is_err());
    assert!(!elsewhere.path().join("file.rs").exists());
    assert!(
        project.files.write("src", "x").is_err(),
        "a folder is not written over"
    );

    std::os::unix::fs::symlink(
        elsewhere.path().join("absent.rs"),
        project.folder.path().join("dangling.rs"),
    )
    .expect("the link is made");
    assert!(project.files.write("dangling.rs", "x").is_err());
    assert!(!elsewhere.path().join("absent.rs").exists());
}

#[test]
fn writes_reach_granted_folders_only() {
    let project = Project::open();
    let elsewhere = tempfile::tempdir().expect("somewhere else");
    let notes = elsewhere.path().join("notes");
    let files = Files::open(project.folder.path())
        .expect("it is a folder")
        .with_granted([notes.clone()]);
    let at = |path: &std::path::Path| path.to_str().expect("a UTF-8 path").to_owned();

    files
        .write(&at(&notes.join("deep/note.md")), "kept\n")
        .expect("a granted folder is written");
    assert_eq!(
        std::fs::read_to_string(notes.join("deep/note.md")).expect("it is there"),
        "kept\n"
    );
    assert!(
        files
            .write(&at(&elsewhere.path().join("beside.md")), "x")
            .is_err()
    );
    assert!(files.write(&at(&notes.join("../escaped.md")), "x").is_err());
    assert!(!elsewhere.path().join("escaped.md").exists());
}
