use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::fd::AsFd as _;

use rustix::event::{PollFd, PollFlags, poll};
use windows_launch::LogTail;

#[test]
fn tail_follows_appended_lines_within_its_limit() {
    let folder = tempfile::tempdir().expect("scratch folder");
    let path = folder.path().join("game.log");
    fs::write(&path, "one\ntwo\nthree\npartial").expect("log");
    let mut tail = LogTail::open(&path, 3).expect("opened");
    assert_eq!(tail.lines().collect::<Vec<_>>(), ["one", "two", "three"]);

    let mut log = OpenOptions::new().append(true).open(&path).expect("append");
    log.write_all(b" line\nfive\n").expect("appended");
    let mut added = 0;
    while added < 2 {
        {
            let fd = tail.as_fd();
            let mut watched = [PollFd::new(&fd, PollFlags::IN)];
            poll(&mut watched, None).expect("poll");
        }
        added += tail.update().expect("updated");
    }
    assert_eq!(
        tail.lines().collect::<Vec<_>>(),
        ["three", "partial line", "five"]
    );
}
