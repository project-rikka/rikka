#![cfg(unix)]

use std::process::Command;

const UNHEARD: &str = "RIKKA_LOG_TEST_UNHEARD";
const TEST: &str = "logging_outlives_the_reader_of_stderr";

#[test]
fn logging_outlives_the_reader_of_stderr() {
    if std::env::var_os(UNHEARD).is_some() {
        rikka_log::install("info");
        tracing::warn!("nobody reads this");
        return;
    }
    let (reader, writer) = std::io::pipe().expect("a pipe");
    drop(reader);
    let status = Command::new(std::env::current_exe().expect("this program"))
        .args(["--exact", TEST, "--nocapture"])
        .env(UNHEARD, "1")
        .stderr(writer)
        .status()
        .expect("the program runs");
    assert!(status.success(), "{status}");
}
