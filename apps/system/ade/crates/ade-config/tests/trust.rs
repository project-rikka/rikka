use std::fs;
use std::os::unix::fs::symlink;

use ade_config::Config;

#[test]
fn trust_covers_only_the_folder_and_its_worktrees() {
    let base = tempfile::tempdir().unwrap();
    let project = base.path().join("project");
    let worktree = project.join(".rikka/worktrees/topic");
    let vendored = project.join("vendored");
    let sibling = base.path().join("project-evil");
    for folder in [&worktree, &vendored, &sibling] {
        fs::create_dir_all(folder).unwrap();
    }
    let escaping = project.join(".rikka/worktrees/escaping");
    symlink(&sibling, &escaping).unwrap();
    let alias = base.path().join("alias");
    symlink(&project, &alias).unwrap();

    let mut config = Config::load();
    assert!(!config.is_trusted(&project));

    config.trust(&alias);
    for trusted in [&project, &alias, &worktree] {
        assert!(config.is_trusted(trusted), "{}", trusted.display());
    }
    let missing = base.path().join("missing");
    for untrusted in [
        &vendored,
        &sibling,
        &escaping,
        &project.join(".rikka/worktrees"),
        &missing,
    ] {
        assert!(!config.is_trusted(untrusted), "{}", untrusted.display());
    }

    config.remove_project(&project);
    assert!(!config.is_trusted(&project));
    assert!(!config.is_trusted(&worktree));
}
