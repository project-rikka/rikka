use rikka_ime::{Preedit, Segment, SegmentStyle};

#[test]
fn preedit_parses_runs_and_byte_caret() {
    assert_eq!(
        Preedit::marked("きょうは", "", 4).segments(),
        [Segment::new("きょうは", SegmentStyle::Underline)]
    );
    assert_eq!(
        Preedit::marked("きょうはいい", "3:3:3:255", 0).segments(),
        [
            Segment::new("きょう", SegmentStyle::Underline),
            Segment::new("はいい", SegmentStyle::Highlight),
        ]
    );
    assert_eq!(
        Preedit::marked("あい", "3:1:99:0", 0).segments(),
        [
            Segment::new("あ", SegmentStyle::Underline),
            Segment::new("い", SegmentStyle::Highlight),
        ],
        "run past end marked beyond text"
    );
    assert_eq!(Preedit::marked("きょう", "", 2).cursor(), 6);
    assert_eq!(Preedit::marked("きょう", "", 99).cursor(), 9);
    assert!(Preedit::marked("", "", 0).is_empty());
}
