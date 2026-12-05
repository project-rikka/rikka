use std::path::Path;

use ade_scope::Scope;

fn write(at: &Path, text: &str) {
    if let Some(folder) = at.parent() {
        std::fs::create_dir_all(folder).expect("the folder is made");
    }
    std::fs::write(at, text).expect("it is written");
}

#[test]
fn linked_worktrees_share_the_main_checkout_folder() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let root = folder.path().canonicalize().expect("it exists");
    let main = root.join("main");
    let absolute = main.join(".rikka/worktrees/absolute");
    let relative = root.join("relative");
    let submodule = main.join("vendor/library");

    write(&main.join(".git/worktrees/absolute/commondir"), "../..\n");
    write(&main.join(".git/worktrees/relative/commondir"), "../..\n");
    write(
        &absolute.join(".git"),
        &format!(
            "gitdir: {}\n",
            main.join(".git/worktrees/absolute").display()
        ),
    );
    write(
        &relative.join(".git"),
        "gitdir: ../main/.git/worktrees/relative\n",
    );
    write(
        &main.join(".git/modules/library/HEAD"),
        "ref: refs/heads/main\n",
    );
    write(
        &submodule.join(".git"),
        "gitdir: ../../.git/modules/library\n",
    );

    for (project, home) in [
        (&main, &main),
        (&absolute, &main),
        (&relative, &main),
        (&submodule, &submodule),
    ] {
        assert_eq!(
            Scope::Project.rikka(Some(project)),
            Some(home.join(".rikka")),
            "{}",
            project.display()
        );
        assert_eq!(Scope::Project.root(Some(project)), Some(project.clone()));
    }
}
