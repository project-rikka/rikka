use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rikka_compositor::{Error, Extent, ProgramFailure};
use rikka_seam::Request;
use rikka_session::desktop::{CAPABILITY, STATUS, Status};

use crate::common::{Harness, run_program};

const EXTENT: Extent = Extent {
    width: 64,
    height: 64,
};
const PATIENCE: Duration = Duration::from_secs(30);
const RECHECK: Duration = Duration::from_millis(50);
const LAST_WORDS: &str = "fake shell is going down";

const CRASHES_ONCE: &str = r#"#!/bin/sh
echo "fake shell is going down" >&2
if [ -e "$XDG_STATE_HOME/survived" ]; then exec sleep 60; fi
: > "$XDG_STATE_HOME/survived"
kill -SEGV $$
"#;

#[test]
fn crashed_shell_restarts_and_leaves_a_report() {
    let harness = Harness::supervising(EXTENT, CRASHES_ONCE);

    let reports = eventually("a crash report", || {
        Some(crash_reports(harness.state())).filter(|reports| !reports.is_empty())
    });
    let report = std::fs::read_to_string(&reports[0]).unwrap();
    assert!(report.starts_with("rikka-shell crashed"), "{report}");
    assert!(report.contains("SIGSEGV"), "{report}");
    assert!(report.contains("restart: in 500ms"), "{report}");
    assert!(report.contains(LAST_WORDS), "{report}");

    eventually("the restarted shell", || status(&harness).pid);
    let log = shell_log(harness.state());
    eventually("both runs in the shell log", || {
        let text = std::fs::read_to_string(&log).ok()?;
        (text.matches(LAST_WORDS).count() == 2).then_some(())
    });
    assert_eq!(crash_reports(harness.state()).len(), 1);
}

#[test]
fn session_ends_with_its_program() {
    let printed = r#"[ -n "$WAYLAND_DISPLAY" ] && exit 0 || exit 9"#;
    assert!(run_program(EXTENT, &["sh", "-c", printed]).is_ok());

    let failed = run_program(EXTENT, &["sh", "-c", "exit 3"]);
    assert!(
        matches!(&failed, Err(Error::Program(ProgramFailure::Exited(status))) if status.code() == Some(3)),
        "{failed:?}"
    );

    let missing = run_program(EXTENT, &["/nonexistent/rikka-kiosk"]);
    assert!(
        matches!(&missing, Err(Error::Program(ProgramFailure::Spawn { .. }))),
        "{missing:?}"
    );
}

fn status(harness: &Harness) -> Status {
    harness.ask(Request::new(CAPABILITY, STATUS))
}

fn crash_reports(state: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(state.join("rikka/crashes")) else {
        return Vec::new();
    };
    let mut reports: Vec<PathBuf> = entries
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension().is_some_and(|extension| extension == "log")
                && path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("rikka-shell-"))
        })
        .collect();
    reports.sort();
    reports
}

fn shell_log(state: &Path) -> PathBuf {
    state.join("rikka/compositors/headless-wayland-harness-shell.log")
}

fn eventually<T>(what: &str, mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + PATIENCE;
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(RECHECK);
    }
}
