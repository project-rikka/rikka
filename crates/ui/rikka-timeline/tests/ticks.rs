use rikka_timeline::{Tick, Ticks};

#[test]
fn ticks_cover_the_shown_frames_from_a_whole_step() {
    let ticks = Ticks {
        major: 30,
        minor: 10,
    };
    let shown: Vec<Tick<u32>> = ticks.across(25.0, 61.5).collect();
    let frames: Vec<u32> = shown.iter().map(|tick| tick.frame).collect();
    assert_eq!(frames, [20, 30, 40, 50, 60]);
    let majors: Vec<bool> = shown.iter().map(|tick| tick.major).collect();
    assert_eq!(majors, [false, true, false, false, true]);
}
