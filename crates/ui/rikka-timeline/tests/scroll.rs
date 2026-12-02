use rikka_timeline::{ScrollExtent, ScrollTrack};

fn track(at: f64, shown: f64, content: f64) -> ScrollTrack {
    ScrollTrack {
        extent: ScrollExtent { at, shown, content },
        from: 10.0,
        length: 200.0,
    }
}

#[test]
fn sliding_the_thumb_reads_back_the_scrolled_position() {
    for at in [0.0, 12.5, 37.0, 50.0] {
        let track = track(at, 50.0, 100.0);
        assert!(
            (track.at_for(track.thumb().start) - at).abs() < 1e-3,
            "{at}"
        );
    }
    let held = track(25.0, 50.0, 100.0);
    let thumb = held.thumb();
    assert_eq!(held.grip(thumb.start + 4.0), 4.0);
    assert_eq!(
        held.grip(thumb.start + thumb.length + 30.0),
        thumb.length / 2.0
    );
}
