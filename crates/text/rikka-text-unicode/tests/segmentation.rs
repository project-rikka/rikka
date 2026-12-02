use rikka_text_unicode::{LineBreaks, WordSegments, graphemes};

use crate::support::breaks::assert_breaks;

#[test]
fn grapheme_break_conformance() {
    assert_breaks(
        "GraphemeBreakTest",
        include_str!("../ucd/auxiliary/GraphemeBreakTest.txt"),
        |text| {
            graphemes(text)
                .map(|(start, cluster)| start + cluster.len())
                .collect()
        },
    );
}

#[test]
fn line_break_conformance() {
    assert_breaks(
        "LineBreakTest",
        include_str!("../ucd/auxiliary/LineBreakTest.txt"),
        |text| {
            LineBreaks::untailored(text)
                .map(|line_break| line_break.offset)
                .collect()
        },
    );
}

#[test]
fn word_break_conformance() {
    assert_breaks(
        "WordBreakTest",
        include_str!("../ucd/auxiliary/WordBreakTest.txt"),
        |text| {
            WordSegments::untailored(text)
                .map(|segment| segment.start + segment.text.len())
                .collect()
        },
    );
}
