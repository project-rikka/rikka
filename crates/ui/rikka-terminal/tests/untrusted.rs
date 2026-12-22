use std::sync::mpsc;
use std::time::Instant;

use rikka_terminal::{Options, Report, Session};
use rikka_types::{Key, Modifiers, Point};
use rikka_ui::clipboard::{self, Selection};

use crate::support::{Running, TIMEOUT, alone};

#[test]
fn color_and_status_queries_are_answered_in_order() {
    let _alone = alone();
    let mut running =
        Running::start("stty raw -echo; printf '\\033]11;?\\033\\\\\\033[c'; exec cat -v");

    let output = running.wait_for("^[[?6c", Modifiers::NONE);

    let color = output.find("^[]11;rgb:").expect("color answer");
    let status = output.find("^[[?6c").expect("status answer");
    assert!(color < status, "saw {output:?}");
}

#[test]
fn unread_answers_stay_bounded() {
    let _alone = alone();
    let mut running = Running::start(
        "stty raw -echo; yes '\u{1b}[c' | head -n 100000 | tr -d '\\n'; sleep 1; \
         count=$(timeout --foreground 1 cat | wc -c); printf 'answered %s.' \"$count\"; exec sleep 30",
    );

    let output = running.wait_for(".", Modifiers::NONE);

    let answered: usize = output
        .split_once("answered ")
        .and_then(|(_, rest)| rest.split_once('.'))
        .and_then(|(count, _)| count.trim().parse().ok())
        .unwrap_or_else(|| panic!("no count in {output:?}"));
    assert!((1..200_000).contains(&answered), "answered {answered}");
}

#[test]
fn a_bracketed_paste_cannot_end_itself() {
    let _alone = alone();
    clipboard::set_text_of(
        Selection::Clipboard,
        "a\u{1b}[201~b\u{9b}201~c\u{3}\u{15}d\te\nf",
    );
    let mut running =
        Running::start("stty raw -echo; printf '\\033[?2004hready\\r\\n'; exec cat -v");
    running.wait_for("ready", Modifiers::NONE);

    running.chord(Key::Char('v'), Modifiers::CONTROL_SHIFT);

    let output = running.wait_for("f^[[201~", Modifiers::NONE);
    assert!(
        output.contains("^[[200~a[201~b201~cd"),
        "the paste carried controls: {output:?}"
    );
}

#[test]
fn marks_on_one_cell_stay_bounded() {
    let _alone = alone();
    let mut running = Running::start(
        "printf 'e'; yes '\u{301}' | head -n 20000 | tr -d '\\n'; printf ' done'; exec sleep 30",
    );

    let output = running.wait_for("done", Modifiers::NONE);

    let marks = output.matches('\u{301}').count();
    assert!((1..5000).contains(&marks), "{marks} marks were kept");
}

#[test]
fn an_endless_title_is_refused() {
    let command = "printf '\\033]2;'; head -c 1000000 /dev/zero | tr '\\0' 'a'; \
                   printf '\\007'; sleep 1; printf '\\033]2;short\\007'; exec sleep 30";
    let options = Options::new().shell("/bin/sh", [String::from("-c"), String::from(command)]);
    let (titles, heard) = mpsc::channel();
    let _session = Session::open(&options, move |report| {
        if let Report::Title(title) = report {
            let _ = titles.send(title);
        }
    })
    .expect("failed to open PTY session");

    let deadline = Instant::now() + TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let title = heard.recv_timeout(left).expect("no title received");
        assert!(title.len() < 1000, "a {} byte title", title.len());
        if title == "short" {
            return;
        }
    }
}

#[test]
fn only_web_mail_and_local_file_links_are_offered() {
    let _alone = alone();
    let links = [
        ("https://example.com/page", true),
        ("mailto:someone@example.com", true),
        ("file:///etc/hostname", true),
        ("file://localhost/etc/hostname", true),
        ("file://other.example/share/run", false),
        ("smb://other.example/share", false),
        ("javascript:alert(1)", false),
    ];
    for (uri, offered) in links {
        let mut running = Running::start(&format!(
            "printf '\\033]8;;{uri}\\033\\\\shown\\033]8;;\\033\\\\\\r\\n'; exec cat"
        ));
        running.wait_shown("shown");

        assert_eq!(running.offers_link(Point::new(2.0, 2.0)), offered, "{uri}");
    }
}
