use std::collections::BTreeSet;

use animator_sound::{
    Applied, ClipEdge, ClipMove, Error, Fade, FadeShape, SoundClip, SoundEdit, TrackFile,
};

use crate::support::{clip, one_track, placed, spans};

#[test]
fn placing_overwrites_what_it_covers() {
    let cases = [
        (
            "inside splits",
            12.0,
            15.0,
            vec![(10.0, 12.0, 0.0), (12.0, 15.0, 50.0), (15.0, 20.0, 5.0)],
        ),
        (
            "head trims start",
            5.0,
            12.0,
            vec![(5.0, 12.0, 50.0), (12.0, 20.0, 2.0)],
        ),
        (
            "tail trims end",
            18.0,
            25.0,
            vec![(10.0, 18.0, 0.0), (18.0, 25.0, 50.0)],
        ),
        ("whole removes", 5.0, 25.0, vec![(5.0, 25.0, 50.0)]),
        (
            "touching keeps",
            20.0,
            30.0,
            vec![(10.0, 20.0, 0.0), (20.0, 30.0, 50.0)],
        ),
        ("exact replaces", 10.0, 20.0, vec![(10.0, 20.0, 50.0)]),
    ];
    for (case, start, end, expected) in cases {
        let (mut arrangement, track) = one_track();
        placed(&mut arrangement, track, clip("a", 10.0, 0.0, 10.0));
        placed(&mut arrangement, track, clip("b", start, 50.0, end - start));
        assert_eq!(spans(&arrangement, track), expected, "{case}");
    }
}

#[test]
fn cut_edges_lose_their_fades() {
    let (mut arrangement, track) = one_track();
    let faded = clip("a", 10.0, 0.0, 10.0)
        .with_fade(ClipEdge::Start, Fade::new(1.0, FadeShape::Linear))
        .with_fade(ClipEdge::End, Fade::new(2.0, FadeShape::SCurve));
    let first = placed(&mut arrangement, track, faded);
    placed(&mut arrangement, track, clip("b", 12.0, 0.0, 3.0));
    let clips = arrangement.track(track).expect("track").clips();
    assert_eq!(clips[0].id(), first, "the head keeps the clip's id");
    assert_eq!(clips[0].fade(ClipEdge::Start).length, 1.0);
    assert!(clips[0].fade(ClipEdge::End).is_none());
    assert_ne!(clips[2].id(), first, "the tail is a new clip");
    assert!(clips[2].fade(ClipEdge::Start).is_none());
    assert_eq!(
        clips[2].fade(ClipEdge::End),
        Fade::new(2.0, FadeShape::SCurve)
    );
}

#[test]
fn trimming_stops_at_media_and_neighbours() {
    let cases = [
        ("start stops at media head", 0, ClipEdge::Start, 2.0, 5.0),
        (
            "start keeps shortest length",
            0,
            ClipEdge::Start,
            19.9999,
            20.0 - SoundClip::SHORTEST,
        ),
        ("end stops at next clip", 0, ClipEdge::End, 40.0, 25.0),
        ("end stops at media tail", 1, ClipEdge::End, 200.0, 115.0),
        (
            "start stops at previous clip",
            1,
            ClipEdge::Start,
            15.0,
            20.0,
        ),
        ("end trims inward", 0, ClipEdge::End, 12.5, 12.5),
    ];
    for (case, index, edge, time, applied) in cases {
        let (mut arrangement, track) = one_track();
        let ids = [
            placed(&mut arrangement, track, clip("a", 10.0, 5.0, 10.0)),
            placed(&mut arrangement, track, clip("b", 25.0, 10.0, 5.0)),
        ];
        let got = arrangement
            .trim_clip(ids[index], edge, time)
            .expect("the clip exists");
        assert!((got - applied).abs() < 1e-9, "{case}: {got}");
        let (_, trimmed) = arrangement.clip(ids[index]).expect("still there");
        let edge_time = match edge {
            ClipEdge::Start => trimmed.start(),
            ClipEdge::End => trimmed.end(),
        };
        assert!((edge_time - applied).abs() < 1e-9, "{case}");
        assert!(
            trimmed.source_in() >= 0.0
                && trimmed.source_in() + trimmed.length() <= trimmed.media_length() + 1e-9,
            "{case}"
        );
    }
}

#[test]
fn trimming_shrinks_the_trimmed_edge_fade_first() {
    let (mut arrangement, track) = one_track();
    let id = placed(
        &mut arrangement,
        track,
        clip("a", 0.0, 0.0, 10.0)
            .with_fade(ClipEdge::Start, Fade::new(4.0, FadeShape::Linear))
            .with_fade(ClipEdge::End, Fade::new(4.0, FadeShape::Linear)),
    );
    arrangement
        .trim_clip(id, ClipEdge::End, 6.0)
        .expect("trims");
    let (_, trimmed) = arrangement.clip(id).expect("clip");
    assert_eq!(trimmed.fade(ClipEdge::Start).length, 4.0);
    assert_eq!(trimmed.fade(ClipEdge::End).length, 2.0);
    arrangement
        .trim_clip(id, ClipEdge::Start, 3.0)
        .expect("trims");
    let (_, trimmed) = arrangement.clip(id).expect("clip");
    assert_eq!(trimmed.fade(ClipEdge::Start).length, 1.0);
    assert_eq!(trimmed.fade(ClipEdge::End).length, 2.0);
}

#[test]
fn splitting_cuts_source_and_fades() {
    let (mut arrangement, track) = one_track();
    let id = placed(
        &mut arrangement,
        track,
        clip("a", 10.0, 5.0, 10.0)
            .with_fade(ClipEdge::Start, Fade::new(1.0, FadeShape::Linear))
            .with_fade(ClipEdge::End, Fade::new(2.0, FadeShape::Linear)),
    );
    let tail = arrangement.split_clip(id, 14.0).expect("splits");
    assert_ne!(tail, id);
    assert_eq!(
        spans(&arrangement, track),
        vec![(10.0, 14.0, 5.0), (14.0, 20.0, 9.0)]
    );
    let (_, head) = arrangement.clip(id).expect("head");
    let (_, after) = arrangement.clip(tail).expect("tail");
    assert_eq!(
        [
            head.fade(ClipEdge::Start).length,
            head.fade(ClipEdge::End).length
        ],
        [1.0, 0.0]
    );
    assert_eq!(
        [
            after.fade(ClipEdge::Start).length,
            after.fade(ClipEdge::End).length
        ],
        [0.0, 2.0]
    );
    for edge in [10.0, 20.0, 30.0] {
        assert!(matches!(
            arrangement.split_clip(id, edge),
            Err(Error::OutsideClip(_))
        ));
    }
}

#[test]
fn moving_overwrites_on_the_destination() {
    let (mut arrangement, music) = one_track();
    let voice = arrangement.add_track("Voice");
    let moved = placed(&mut arrangement, music, clip("a", 0.0, 0.0, 10.0));
    placed(&mut arrangement, voice, clip("b", 5.0, 0.0, 10.0));
    arrangement.move_clip(moved, voice, 10.0).expect("moves");
    assert!(spans(&arrangement, music).is_empty());
    assert_eq!(
        spans(&arrangement, voice),
        vec![(5.0, 10.0, 0.0), (10.0, 20.0, 0.0)]
    );
    assert_eq!(arrangement.clip(moved).expect("moved").0.id(), voice);
    arrangement
        .move_clip(moved, voice, 2.0)
        .expect("moves back over b");
    assert_eq!(
        spans(&arrangement, voice),
        vec![(2.0, 12.0, 0.0)],
        "the rest of b lies under the moved clip"
    );
    assert!(matches!(
        arrangement.move_clip(moved, voice, -1.0),
        Err(Error::BeforeZero)
    ));
}

#[test]
fn moving_together_keeps_the_moved_clips_whole() {
    let (mut arrangement, music) = one_track();
    let voice = arrangement.add_track("Voice");
    let first = placed(&mut arrangement, music, clip("a", 0.0, 0.0, 4.0));
    let second = placed(&mut arrangement, music, clip("b", 4.0, 10.0, 4.0));
    let under = placed(&mut arrangement, voice, clip("c", 0.0, 0.0, 20.0));
    let moves = [first, second].map(|clip| ClipMove {
        clip,
        track: music,
        start: if clip == first { 3.0 } else { 7.0 },
    });
    arrangement
        .apply(&SoundEdit::MoveClips(moves.to_vec()))
        .expect("moves both");
    assert_eq!(
        spans(&arrangement, music),
        vec![(3.0, 7.0, 0.0), (7.0, 11.0, 10.0)],
        "the first clip never cut into the second"
    );
    arrangement
        .apply(&SoundEdit::MoveClips(vec![ClipMove {
            clip: second,
            track: voice,
            start: 5.0,
        }]))
        .expect("moves across tracks");
    assert_eq!(
        spans(&arrangement, voice),
        vec![(0.0, 5.0, 0.0), (5.0, 9.0, 10.0), (9.0, 20.0, 9.0)]
    );
    assert_eq!(arrangement.clip(under).expect("head kept").1.end(), 5.0);
    let refused = arrangement.apply(&SoundEdit::MoveClips(vec![ClipMove {
        clip: first,
        track: voice,
        start: f64::NAN,
    }]));
    assert!(matches!(refused, Err(Error::NotFinite)));
    assert_eq!(
        spans(&arrangement, music),
        vec![(3.0, 7.0, 0.0)],
        "a refused move changes nothing"
    );
}

#[test]
fn splitting_at_a_time_cuts_only_the_clips_under_it() {
    let (mut arrangement, music) = one_track();
    let voice = arrangement.add_track("Voice");
    let long = placed(&mut arrangement, music, clip("a", 0.0, 0.0, 10.0));
    let short = placed(&mut arrangement, voice, clip("b", 0.0, 0.0, 2.0));
    let applied = arrangement
        .apply(&SoundEdit::SplitClips {
            clips: vec![long, short],
            time: 5.0,
        })
        .expect("splits");
    let Applied::Clips(tails) = applied else {
        panic!("a split names its tails, got {applied:?}");
    };
    assert_eq!(tails.len(), 1);
    assert_eq!(
        spans(&arrangement, music),
        vec![(0.0, 5.0, 0.0), (5.0, 10.0, 5.0)]
    );
    assert_eq!(spans(&arrangement, voice), vec![(0.0, 2.0, 0.0)]);
}

#[test]
fn placing_rejects_invalid_clips() {
    let (mut arrangement, track) = one_track();
    let cases = [
        ("past media", clip("a", 0.0, 95.0, 10.0)),
        ("before zero", clip("a", -1.0, 0.0, 10.0)),
        ("empty", clip("a", 0.0, 0.0, 0.0)),
        ("loud", clip("a", 0.0, 0.0, 1.0).with_gain(40.0)),
        ("not finite", clip("a", f64::NAN, 0.0, 1.0)),
    ];
    for (case, invalid) in cases {
        let refused = arrangement.place_clip(track, invalid);
        let expected = match case {
            "past media" => matches!(refused, Err(Error::OutsideMedia)),
            "before zero" => matches!(refused, Err(Error::BeforeZero)),
            "empty" => matches!(refused, Err(Error::TooShort)),
            "loud" => matches!(refused, Err(Error::GainOutOfRange(_))),
            _ => matches!(refused, Err(Error::NotFinite)),
        };
        assert!(expected, "{case}: {refused:?}");
    }
    assert!(arrangement.track(track).expect("track").clips().is_empty());
}

#[test]
fn tracks_reorder_and_replace_keeps_ids_unique() {
    let (mut arrangement, music) = one_track();
    let voice = arrangement.add_track("Voice");
    let effects = arrangement.add_track("Effects");
    arrangement.move_track(effects, 0).expect("moves");
    let order: Vec<_> = arrangement
        .tracks()
        .iter()
        .map(|track| track.id())
        .collect();
    assert_eq!(order, [effects, music, voice]);
    let kept = placed(&mut arrangement, voice, clip("a", 0.0, 0.0, 5.0));
    let loaded = TrackFile::from_track(arrangement.track(voice).expect("voice"))
        .track()
        .expect("reads back");
    assert_eq!(loaded.id(), music, "a loaded track names the first track");
    arrangement.replace_track(loaded).expect("replaces");
    let ids: BTreeSet<_> = arrangement
        .tracks()
        .iter()
        .flat_map(|track| track.clips().iter().map(|clip| clip.id()))
        .collect();
    assert_eq!(ids.len(), 2, "the replaced track's clip got a fresh id");
    assert_eq!(arrangement.clip(kept).expect("kept").0.id(), voice);
    arrangement.remove_track(voice).expect("removes");
    assert!(matches!(
        arrangement.rename_track(voice, "Gone"),
        Err(Error::UnknownTrack(_))
    ));
}
