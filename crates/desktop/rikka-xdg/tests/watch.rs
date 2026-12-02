use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rikka_xdg::Watch;

fn wait(changes: &AtomicUsize, count: usize) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if changes.load(Ordering::Relaxed) >= count {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn replaced_symlink_is_change() {
    let root = tempfile::tempdir().expect("a directory to work in");
    let installed = root.path().join("one/applications");
    let then_installed = root.path().join("two/applications");
    std::fs::create_dir_all(&installed).expect("the first generation");
    std::fs::create_dir_all(&then_installed).expect("the second");
    let profile = root.path().join("profile");
    std::os::unix::fs::symlink(root.path().join("one"), &profile).expect("the link");

    let changes = Arc::new(AtomicUsize::new(0));
    let counting = Arc::clone(&changes);
    let _watch = Watch::folder(&profile.join("applications"), move || {
        counting.fetch_add(1, Ordering::Relaxed);
    })
    .expect("a watch");

    std::fs::remove_file(&profile).expect("a generation is a link replaced");
    std::os::unix::fs::symlink(root.path().join("two"), &profile).expect("the next one");

    assert!(wait(&changes, 1), "replacing the link went unheard");
}
