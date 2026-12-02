use rikka_video::{Error, Keyframes, first_frame, trim};
use std::path::Path;
use std::time::Duration;

use crate::support::{FPS, HEIGHT, WIDTH, recording, shade};

fn brightness(path: &Path) -> u8 {
    let picture = first_frame(path).expect("the first frame of the cut");
    let middle = ((HEIGHT / 2 * WIDTH + WIDTH / 2) * 4) as usize;
    picture.rgba8()[middle]
}

#[test]
fn trim_keeps_only_range() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("Screencast.mp4");
    if !recording(&path, false) {
        return;
    }
    let cut = directory.path().join("Screencast cut.mp4");

    let keyframes = Keyframes::scan(&path).expect("the places it can be cut");
    let start = keyframes
        .nearest(Duration::from_secs(2))
        .expect("a keyframe to start from");
    let end = start + Duration::from_secs(2);
    let trimmed = trim(&path, &cut, start..end).expect("the cut");

    assert_eq!(trimmed.start, start, "the cut starts where it was asked to");
    assert!(
        trimmed.end <= end,
        "the cut keeps nothing the recording was to lose: {trimmed:?}"
    );
    assert!(
        trimmed.end + Duration::from_millis(500) > end,
        "the cut ends where it was asked to: {trimmed:?}"
    );

    let started = (start.as_secs_f64() * f64::from(FPS)).round() as u32;
    let shown = brightness(&cut);
    assert!(
        shown.abs_diff(shade(started)) < 12,
        "the cut opens on the frame it was cut at: {shown} against {}",
        shade(started)
    );

    let inside = Keyframes::scan(&cut).expect("the places the cut can be cut");
    assert_eq!(
        inside.times().first(),
        Some(&Duration::ZERO),
        "what is kept begins at the start of its own timeline"
    );
    let whole = std::fs::metadata(&path).expect("the recording").len();
    let part = std::fs::metadata(&cut).expect("the cut").len();
    assert!(part < whole, "the cut is smaller than the recording");
}

#[test]
fn empty_trim_is_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("Screencast.mp4");
    if !recording(&path, false) {
        return;
    }
    let cut = directory.path().join("Screencast cut.mp4");

    let cases = [
        (
            Duration::from_secs(4)..Duration::from_secs(2),
            "a backwards cut",
        ),
        (
            Duration::from_secs(600)..Duration::from_secs(700),
            "a cut beyond the end",
        ),
    ];
    for (span, case) in cases {
        assert!(
            matches!(trim(&path, &cut, span), Err(Error::EmptyCut)),
            "{case} keeps nothing"
        );
    }
    assert!(
        matches!(
            trim(&path, &path, Duration::ZERO..Duration::from_secs(2)),
            Err(Error::OverSource)
        ),
        "a cut is never written over the recording it reads"
    );
}
