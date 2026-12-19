use youtube_stream::{Codec, Master};

const RECORDED: &str = "apps/system/social/crates/youtube/youtube-stream/tests/data/master.m3u8";

fn master() -> Master {
    Master::parse(&std::fs::read_to_string(RECORDED).expect("the recorded manifest is readable"))
}

#[test]
fn master_lists_variants_audio_and_captions() {
    let master = master();
    assert_eq!(master.variants.len(), 17);
    assert_eq!(master.tiers(), [2160, 1440, 1080, 720, 480, 360, 240, 144]);
    let groups: Vec<&str> = master
        .audio
        .iter()
        .map(|audio| audio.group.as_str())
        .collect();
    assert_eq!(groups, ["233", "234"]);
    let english = master
        .captions
        .iter()
        .find(|track| track.language == "en")
        .expect("English captions");
    assert_eq!(english.name, "English");
    assert!(master.captions.iter().any(|track| track.language == "ja"));
    assert!(master.loudness.is_some_and(|loudness| loudness < 0.0));
}

#[test]
fn pick_prefers_hardware_codec_within_ceiling() {
    let master = master();
    let pick = master.pick(Some(1080), None).expect("a pick");
    assert_eq!((pick.picture.width, pick.picture.height), (1920, 1080));
    assert_eq!(pick.picture.codec, Codec::Avc);
    assert_eq!(pick.sound.map(|sound| sound.group.as_str()), Some("234"));
}

#[test]
fn pick_climbs_past_hardware_codec_without_ceiling() {
    let master = master();
    let pick = master.pick(None, None).expect("a pick");
    assert_eq!(pick.picture.height, 2160);
    assert_eq!(pick.picture.codec, Codec::Vp9);
}

#[test]
fn pick_below_every_tier_takes_smallest() {
    let master = master();
    let pick = master.pick(Some(100), None).expect("a pick");
    assert_eq!(pick.picture.tier(), 144);
}

#[test]
fn single_voice_offers_no_choice() {
    assert!(master().voices().is_empty());
}
