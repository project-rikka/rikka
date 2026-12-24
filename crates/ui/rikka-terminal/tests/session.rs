use std::time::Instant;

use rikka_terminal::{Options, Report, Session};
use rikka_types::{Key, Modifiers, Point};

use crate::support::{Running, TIMEOUT, alone};

#[test]
fn input_reaches_pty_and_output_renders() {
    let _alone = alone();
    let mut running = Running::start("cat");
    running.click(Point::new(0.5, 0.5), Modifiers::NONE);

    for key in [Key::Char('h'), Key::Char('i'), Key::Enter] {
        running.chord(key, Modifiers::NONE);
    }

    running.wait_for("hi\nhi", Modifiers::NONE);
}

#[test]
fn drop_terminates_child() {
    let options = Options::new().shell("/bin/sh", [String::from("-c"), String::from("sleep 60")]);
    let session = Session::open(&options, |_: Report| {}).expect("failed to open PTY session");

    let started = Instant::now();
    drop(session);

    assert!(started.elapsed() < TIMEOUT, "drop blocked on child exit",);
}

#[test]
fn focus_reports_follow_focus() {
    let _alone = alone();
    let mut running =
        Running::start(r#"stty raw -echo; printf '\033[?1004h'; printf 'ready\n'; cat -v"#);
    running.wait_for("ready", Modifiers::NONE);
    running.click(Point::new(0.5, 0.5), Modifiers::NONE);

    running.activate(false);
    running.activate(true);
    running.chord(Key::Char('z'), Modifiers::NONE);

    let output = running.wait_for("z", Modifiers::NONE);
    let sent = output
        .split_once("ready")
        .map_or("", |(_, sent)| sent.trim());
    let toggled = sent.strip_prefix("^[[I").unwrap_or(sent);
    assert_eq!(toggled, "^[[O^[[Iz", "{output:?}");
}

#[test]
fn a_character_cut_between_reads_loses_nothing_after_it() {
    let _alone = alone();
    let mut running = Running::start(
        "stty raw -echo; printf '\\320'; sleep 0.3; printf '\\260 \\320\\261 done'; exec sleep 30",
    );

    let output = running.wait_for("done", Modifiers::NONE);

    assert!(output.contains("а б done"), "saw {output:?}");
}
