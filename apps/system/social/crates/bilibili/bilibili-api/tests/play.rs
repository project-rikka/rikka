use std::time::Duration;

use bilibili_api::{Cid, Codec, Locked, PlayInfo, Sound, envelope};

fn info() -> PlayInfo {
    let body = super::data("playurl.json");
    PlayInfo::from_json(Cid::new(279_786), envelope(&body).expect("success"))
        .expect("streams parse")
}

#[test]
fn tiers_and_locks_follow_the_answer() {
    let info = info();
    assert_eq!(info.tiers(), vec![80, 64]);
    assert_eq!(info.duration, Duration::from_secs(215));
    assert_eq!(info.resume, Some(Duration::from_secs(42)));
    let locked: Vec<(u32, Option<Locked>)> = info
        .qualities
        .iter()
        .map(|quality| (quality.qn, quality.locked))
        .collect();
    assert_eq!(
        locked,
        vec![
            (120, Some(Locked::Premium)),
            (80, None),
            (64, None),
            (32, Some(Locked::Premium))
        ]
    );
}

#[test]
fn pick_prefers_codec_order_within_the_ceiling() {
    let info = info();
    let avc = info
        .pick(None, &[Codec::Avc, Codec::Hevc], Sound::Standard)
        .expect("a stream");
    assert_eq!((avc.video.qn, avc.video.codec), (80, Codec::Avc));
    assert_eq!(avc.audio.map(|audio| audio.id), Some(30280));
    let hevc = info
        .pick(Some(80), &[Codec::Hevc, Codec::Avc], Sound::Standard)
        .expect("a stream");
    assert_eq!(hevc.video.codec, Codec::Hevc);
    let capped = info
        .pick(Some(64), &[Codec::Avc], Sound::Standard)
        .expect("a stream");
    assert_eq!(capped.video.qn, 64);
    let below = info
        .pick(Some(16), &[Codec::Avc], Sound::Standard)
        .expect("a stream");
    assert_eq!(below.video.qn, 64);
}

#[test]
fn peer_hosts_are_tried_last() {
    let info = info();
    let pick = info
        .pick(None, &[Codec::Avc], Sound::Standard)
        .expect("a stream");
    assert_eq!(
        pick.video.source.best(),
        Some("https://upos-sz-mirrorcos.bilivideo.com/upgcxcode/80-avc.m4s?deadline=1")
    );
    assert!(pick.video.source.is_stale());
}
