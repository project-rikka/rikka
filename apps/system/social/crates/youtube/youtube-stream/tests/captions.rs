use std::time::Duration;

use youtube_stream::Captions;

pub(crate) const AUTOMATIC: &str = "WEBVTT
Kind: captions
Language: en

00:00:01.360 --> 00:00:03.040 align:start position:0%
we're<00:00:01.600><c> no</c><00:00:01.900><c> strangers</c>

00:00:03.040 --> 00:00:03.050 align:start position:0%
we're no strangers

00:00:03.050 --> 00:00:05.000 align:start position:0%
we're no strangers
to love &amp; more
";

#[test]
fn captions_strip_timing_tags_and_rolling_lines() {
    let captions = Captions::parse(AUTOMATIC);
    assert_eq!(captions.cues().len(), 2);
    assert_eq!(captions.cues()[0].text, "we're no strangers");
    assert_eq!(captions.cues()[1].text, "to love & more");
    assert_eq!(captions.cues()[0].start, Duration::from_millis(1360));
}

#[test]
fn captions_show_cue_at_time() {
    let captions = Captions::parse(AUTOMATIC);
    assert_eq!(
        captions.at(Duration::from_secs(2)).as_deref(),
        Some("we're no strangers")
    );
    assert_eq!(
        captions.at(Duration::from_secs(4)).as_deref(),
        Some("to love & more")
    );
    assert!(captions.at(Duration::from_secs(6)).is_none());
}
