use animator_screen::Timing;

#[test]
fn timeline_time_maps_to_video_time() {
    let base = Timing {
        start: 2.0,
        ..Timing::default()
    };
    let looping = Timing {
        looping: true,
        ..base
    };
    let trimmed = Timing {
        trim_in: 1.0,
        trim_out: 3.0,
        ..base
    };
    let doubled = Timing { speed: 2.0, ..base };
    let cases = [
        (
            "before the start the screen is dark",
            base,
            1.0,
            Some(10.0),
            None,
        ),
        (
            "at the start the first frame",
            base,
            2.0,
            Some(10.0),
            Some(0.0),
        ),
        ("it plays along", base, 5.0, Some(10.0), Some(3.0)),
        (
            "past the end it holds the last frame",
            base,
            20.0,
            Some(10.0),
            Some(10.0),
        ),
        ("a loop wraps", looping, 13.0, Some(10.0), Some(1.0)),
        ("an unknown length plays on", base, 30.0, None, Some(28.0)),
        (
            "a trim starts inside the file",
            trimmed,
            2.0,
            Some(10.0),
            Some(1.0),
        ),
        ("a trim ends early", trimmed, 9.0, Some(10.0), Some(3.0)),
        (
            "a looped trim wraps within it",
            Timing {
                looping: true,
                ..trimmed
            },
            5.0,
            Some(10.0),
            Some(2.0),
        ),
        (
            "speed scales the elapsed time",
            doubled,
            4.0,
            Some(10.0),
            Some(4.0),
        ),
        (
            "a trim past the file holds its end",
            Timing {
                trim_in: 12.0,
                ..base
            },
            4.0,
            Some(10.0),
            Some(10.0),
        ),
    ];
    for (case, timing, time, duration, expected) in cases {
        let local = timing.local(time, duration);
        let matches = match (local, expected) {
            (Some(local), Some(expected)) => (local - expected).abs() < 1e-4,
            (None, None) => true,
            _ => false,
        };
        assert!(matches, "{case}: {local:?}, expected {expected:?}");
    }
}
