use std::collections::BTreeSet;

use animator_sound::{
    Applied, Arrangement, ClipBoard, ClipEdge, ClipId, Error, Fade, FadeShape, SoundEdit, TrackId,
};

use crate::support::{clip, placed, spans};

struct Scene {
    arrangement: Arrangement,
    tracks: [TrackId; 3],
    drums: ClipId,
    voice: ClipId,
}

fn scene() -> Scene {
    let mut arrangement = Arrangement::default();
    let tracks = ["Drums", "Bass", "Voice"].map(|name| arrangement.add_track(name));
    let faded = clip("drums", 10.0, 2.0, 4.0)
        .with_gain(-6.0)
        .with_fade(ClipEdge::Start, Fade::new(1.0, FadeShape::SCurve));
    let drums = placed(&mut arrangement, tracks[0], faded);
    placed(&mut arrangement, tracks[1], clip("bass", 0.0, 0.0, 30.0));
    let voice = placed(&mut arrangement, tracks[2], clip("voice", 12.0, 5.0, 6.0));
    Scene {
        arrangement,
        tracks,
        drums,
        voice,
    }
}

fn names(arrangement: &Arrangement) -> Vec<&str> {
    arrangement
        .tracks()
        .iter()
        .map(|track| track.name())
        .collect()
}

#[test]
fn copying_keeps_relative_times_and_track_offsets() {
    let scene = scene();
    let board = ClipBoard::copy(
        &scene.arrangement,
        &BTreeSet::from([scene.drums, scene.voice]),
    )
    .expect("a board");
    assert_eq!(board.top(), scene.tracks[0]);
    assert_eq!((board.start(), board.end()), (10.0, 18.0));
    assert_eq!(board.lanes(), 3, "the gap track keeps its place");
    let mut arrangement = scene.arrangement.clone();
    let Applied::Clips(pasted) = arrangement
        .apply(&SoundEdit::PasteClips {
            board,
            track: Some(scene.tracks[1]),
            at: 40.0,
        })
        .expect("pastes")
    else {
        panic!("a paste reports its clips");
    };
    assert_eq!(pasted.len(), 2);
    assert_eq!(names(&arrangement), ["Drums", "Bass", "Voice", "Voice"]);
    let bass = spans(&arrangement, scene.tracks[1]);
    assert_eq!(bass[1], (40.0, 44.0, 2.0), "drums land on the chosen track");
    let created = arrangement.tracks()[3].id();
    assert_eq!(spans(&arrangement, created), [(42.0, 48.0, 5.0)]);
    let (_, copy) = arrangement.clip(pasted[0]).expect("the pasted clip");
    assert_eq!(copy.gain_db(), -6.0);
    assert_eq!(
        copy.fade(ClipEdge::Start),
        Fade::new(1.0, FadeShape::SCurve)
    );
}

#[test]
fn pasting_overwrites_what_it_covers() {
    let scene = scene();
    let board =
        ClipBoard::copy(&scene.arrangement, &BTreeSet::from([scene.drums])).expect("a board");
    let mut arrangement = scene.arrangement.clone();
    arrangement
        .paste_clips(&board, Some(scene.tracks[1]), 20.0)
        .expect("pastes");
    assert_eq!(
        spans(&arrangement, scene.tracks[1]),
        [(0.0, 20.0, 0.0), (20.0, 24.0, 2.0), (24.0, 30.0, 24.0)]
    );
}

#[test]
fn duplicating_lands_after_the_selection_on_the_same_tracks() {
    let scene = scene();
    let board = ClipBoard::copy(
        &scene.arrangement,
        &BTreeSet::from([scene.drums, scene.voice]),
    )
    .expect("a board");
    let mut arrangement = scene.arrangement.clone();
    arrangement
        .paste_clips(&board, Some(board.top()), board.end())
        .expect("duplicates");
    assert_eq!(
        spans(&arrangement, scene.tracks[0]),
        [(10.0, 14.0, 2.0), (18.0, 22.0, 2.0)]
    );
    assert_eq!(
        spans(&arrangement, scene.tracks[2]),
        [(12.0, 18.0, 5.0), (20.0, 26.0, 5.0)]
    );
    assert_eq!(arrangement.tracks().len(), 3);
}

#[test]
fn pasting_without_a_track_adds_tracks_below() {
    let scene = scene();
    let board = ClipBoard::copy(
        &scene.arrangement,
        &BTreeSet::from([scene.drums, scene.voice]),
    )
    .expect("a board");
    let mut empty = Arrangement::default();
    empty.paste_clips(&board, None, 0.0).expect("pastes");
    assert_eq!(names(&empty), ["Drums", "Bass", "Voice"]);
    assert_eq!(
        spans(&empty, empty.tracks()[2].id()),
        [(2.0, 8.0, 5.0)],
        "relative times start at the paste time"
    );
}

#[test]
fn copying_and_pasting_refuse_what_cannot_be() {
    let scene = scene();
    assert!(ClipBoard::copy(&scene.arrangement, &BTreeSet::new()).is_none());
    let board =
        ClipBoard::copy(&scene.arrangement, &BTreeSet::from([scene.drums])).expect("a board");
    let mut other = Arrangement::default();
    let stranger = ["One", "Two", "Three", "Four"]
        .map(|name| other.add_track(name))
        .last()
        .copied()
        .expect("a fourth track");
    let mut arrangement = scene.arrangement.clone();
    assert!(matches!(
        arrangement.paste_clips(&board, Some(scene.tracks[0]), -1.0),
        Err(Error::BeforeZero)
    ));
    assert!(matches!(
        arrangement.paste_clips(&board, Some(scene.tracks[0]), f64::NAN),
        Err(Error::NotFinite)
    ));
    assert!(matches!(
        arrangement.paste_clips(&board, Some(stranger), 1.0),
        Err(Error::UnknownTrack(_))
    ));
    assert_eq!(
        arrangement, scene.arrangement,
        "a refused paste changes nothing"
    );
}
