use ade_git::{Error, State};

use crate::support::{Linked, commit, git, linked};

const FAR: [&str; 2] = ["far.txt", "far\n"];

const NEAR: [&str; 2] = ["near.txt", "near\n"];

fn diverge(
    linked: &Linked,
    [far, far_text]: [&str; 2],
    [near, near_text]: [&str; 2],
) -> Option<()> {
    let other = linked.other();
    commit(&other, far, far_text, "far")?;
    git(&other, &["push", "--quiet"])?;
    commit(linked.root(), near, near_text, "near")
}

#[test]
fn pull_merges_diverged_branch_without_settings() {
    let Some(linked) = linked() else {
        return;
    };
    diverge(&linked, FAR, NEAR).expect("both sides commit");
    linked.repo.fetch("origin", |_| {}).expect("it fetches");
    let status = linked.repo.status().expect("git says where it is");
    assert_eq!((status.ahead(), status.behind()), (1, 1));

    linked.repo.pull(&status, |_| {}).expect("it merges");

    let after = linked.repo.status().expect("git says where it is now");
    assert_eq!((after.ahead(), after.behind()), (2, 0));
    assert!(linked.root().join(FAR[0]).is_file());
    assert_eq!(linked.repo.history().expect("commits").len(), 4);
}

#[test]
fn pull_stops_on_conflicts() {
    let Some(linked) = linked() else {
        return;
    };
    diverge(
        &linked,
        ["src/main.rs", "fn main() {\n    let one = 2;\n}\n"],
        ["src/main.rs", "fn main() {\n    let one = 3;\n}\n"],
    )
    .expect("both sides change one line");
    let status = linked.repo.status().expect("git says where it is");

    let pulled = linked.repo.pull(&status, |_| {});

    assert!(matches!(pulled, Err(Error::Conflicts)), "{pulled:?}");
    let after = linked.repo.status().expect("git says where it stopped");
    assert!(
        after
            .changes()
            .iter()
            .any(|change| change.state() == State::Conflicted)
    );
}

#[test]
fn push_is_rejected_when_remote_moved() {
    let Some(linked) = linked() else {
        return;
    };
    diverge(&linked, FAR, NEAR).expect("both sides commit");
    let status = linked.repo.status().expect("git says where it is");

    let pushed = linked.repo.push(&status, |_| {});

    assert!(matches!(pushed, Err(Error::Rejected)), "{pushed:?}");
}
