use std::time::Duration;

use video_editor_project::{Rate, Timecode};

fn formatted(frame: i64, rate: Rate) -> String {
    Timecode::from_frame(frame, rate).to_string()
}

#[test]
fn drop_frame_timecode_skips_labels() {
    assert_eq!(formatted(25 * 3661 + 3, Rate::PAL), "01:01:01:03");
    assert_eq!(formatted(-30, Rate::VIDEO), "-00:00:01:00");
    assert_eq!(formatted(1799, Rate::NTSC_VIDEO), "00:00:59;29");
    assert_eq!(formatted(1800, Rate::NTSC_VIDEO), "00:01:00;02");
    assert_eq!(formatted(17_981, Rate::NTSC_VIDEO), "00:09:59;29");
    assert_eq!(formatted(17_982, Rate::NTSC_VIDEO), "00:10:00;00");
    assert_eq!(formatted(107_892, Rate::NTSC_VIDEO), "01:00:00;00");
    assert_eq!(formatted(3600, Rate::NTSC_HIGH), "00:01:00;04");
    assert_eq!(formatted(35_964, Rate::NTSC_HIGH), "00:10:00;00");
    assert_eq!(formatted(24, Rate::NTSC_FILM), "00:00:01:00");
}

#[test]
fn fractional_rates_map_frames_exactly() {
    let rate = Rate::NTSC_VIDEO;
    assert_eq!(rate.start_of(30_000), Duration::from_secs(1001));
    assert_eq!(rate.frames_in(Duration::from_secs(1001)), 30_000);
    assert_eq!(rate.frames_in(rate.start_of(17)), 17);
}
