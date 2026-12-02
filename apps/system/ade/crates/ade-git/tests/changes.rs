use std::path::Path;

use ade_git::{Line, Repo, State};

use crate::support::{git, repository, write};

#[test]
fn non_repository_is_rejected() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    if git(folder.path(), &["rev-parse", "--show-toplevel"]).is_some() {
        return;
    }
    assert!(Repo::discover(folder.path()).is_err());
}

#[test]
fn reads_every_change_kind() {
    let Some((folder, repo)) = repository() else {
        return;
    };
    let root = folder.path();
    write(root, "src/main.rs", "fn main() {\n    let one = 2;\n}\n");
    write(root, "notes.txt", "a new file\n");
    write(root, "target/build.log", "ignored\n");

    let status = repo.status().expect("git says what changed");
    assert_eq!(status.branch(), Some("main"));
    assert!(status.is_born());

    let states: Vec<(&Path, State)> = status
        .changes()
        .iter()
        .map(|change| (change.path(), change.state()))
        .collect();
    assert_eq!(
        states,
        [
            (Path::new("notes.txt"), State::Untracked),
            (Path::new("src/main.rs"), State::Modified),
        ],
        "what .gitignore keeps out is not a change"
    );

    let edited = repo
        .diff(&status.changes()[1], status.is_born())
        .expect("a diff of the edit");
    assert_eq!((edited.added(), edited.removed()), (1, 1));
    assert_eq!(edited.files()[0].path(), Path::new("src/main.rs"));
    assert!(edited.files()[0].lines().contains(&Line::Added {
        content: "    let one = 2;".to_owned(),
        at: 2
    }));

    let arrived = repo
        .diff(&status.changes()[0], status.is_born())
        .expect("a diff of the new file");
    assert_eq!((arrived.added(), arrived.removed()), (1, 0));
    assert_eq!(
        arrived.files()[0].path(),
        Path::new("notes.txt"),
        "a file git is not tracking is still named the way the project names it"
    );
}
