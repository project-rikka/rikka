use std::time::Instant;

use rikka_types::{Modifiers, Point};
use rikka_ui::clipboard::{self, Selection};

use crate::support::{POLL_INTERVAL, Running, TIMEOUT, alone};

#[test]
fn pointer_selection_sets_primary() {
    let _alone = alone();
    clipboard::set_text_of(Selection::Primary, "");
    let mut running = Running::start("printf 'taken by the pointer\\n'; sleep 30");

    running.wait_for("taken by the pointer", Modifiers::NONE);

    let primary = clipboard::text_of(Selection::Primary).unwrap_or_default();
    assert!(
        primary.contains("taken by the pointer"),
        "primary selection: {primary:?}",
    );
}

#[test]
fn mouse_reporting_encodes_position() {
    let _alone = alone();
    let mut running = Running::start("printf '\\033[?1006h\\033[?1000h'; cat -v");

    let deadline = Instant::now() + TIMEOUT;
    let output = loop {
        running.click(Point::new(0.5, 0.5), Modifiers::NONE);
        let output = running.swept(Modifiers::SHIFT);
        if output.contains("^[[<0;1;1M") {
            break output;
        }
        assert!(
            Instant::now() < deadline,
            "no mouse report received, saw {output:?}",
        );
        std::thread::sleep(POLL_INTERVAL);
    };

    assert!(
        output.contains("^[[<0;1;1m"),
        "no release report: {output:?}",
    );
}
