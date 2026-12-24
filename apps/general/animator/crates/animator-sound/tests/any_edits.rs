use std::collections::BTreeSet;

use animator_sound::{
    Arrangement, ArrangementFile, ClipBoard, ClipEdge, ClipId, ClipMove, Fade, FadeShape,
    SoundClip, SoundEdit, TrackId,
};
use rikka_test_property::{Property, Source, StateMachine};

use crate::support::MEDIA_LENGTH;

const TOLERANCE: f64 = 1e-6;

#[derive(Default)]
struct Editing {
    arrangement: Arrangement,
}

fn time(source: &mut Source) -> f64 {
    match source.below(32) {
        0 => source.any_float(),
        1..=12 => f64::from(source.int(0..=60_u32)),
        _ => source.float(-5.0..=150.0),
    }
}

fn edge(source: &mut Source) -> ClipEdge {
    source.pick(&[ClipEdge::Start, ClipEdge::End])
}

impl Editing {
    fn tracks(&self) -> Vec<TrackId> {
        self.arrangement
            .tracks()
            .iter()
            .map(|track| track.id())
            .collect()
    }

    fn clips(&self) -> Vec<ClipId> {
        self.arrangement
            .tracks()
            .iter()
            .flat_map(|track| track.clips().iter().map(SoundClip::id))
            .collect()
    }

    fn picked(&self, source: &mut Source) -> Vec<ClipId> {
        let clips = self.clips();
        match clips.is_empty() {
            true => Vec::new(),
            false => source.vec(0..=4, |source| source.pick(&clips)),
        }
    }
}

impl StateMachine for Editing {
    type Operation = SoundEdit;

    fn operation(&self, source: &mut Source) -> SoundEdit {
        let tracks = self.tracks();
        let clips = self.clips();
        if tracks.is_empty() || source.below(16) == 0 {
            return SoundEdit::AddTrack {
                name: "Track".to_owned(),
            };
        }
        let track = source.pick(&tracks);
        if clips.is_empty() || source.below(4) == 0 {
            let source_in = source.float(0.0..=MEDIA_LENGTH);
            return SoundEdit::AddClip {
                track,
                clip: SoundClip::new("/music/a.flac", MEDIA_LENGTH)
                    .with_start(time(source))
                    .with_source(source_in, source.float(0.0..=MEDIA_LENGTH) - source_in)
                    .with_fade(
                        edge(source),
                        Fade::new(source.float(0.0..=20.0), FadeShape::Linear),
                    ),
            };
        }
        let clip = source.pick(&clips);
        match source.below(8) {
            0 => SoundEdit::MoveClips(
                self.picked(source)
                    .into_iter()
                    .map(|clip| ClipMove {
                        clip,
                        track: source.pick(&tracks),
                        start: time(source),
                    })
                    .collect(),
            ),
            1..=2 => SoundEdit::TrimClip {
                clip,
                edge: edge(source),
                time: time(source),
            },
            3 => SoundEdit::SplitClips {
                clips: self.picked(source),
                time: time(source),
            },
            4 => SoundEdit::RemoveClips(self.picked(source)),
            5 => SoundEdit::Fade {
                clip,
                edge: edge(source),
                fade: Fade::new(time(source), FadeShape::SCurve),
            },
            6 => SoundEdit::RemoveTrack(track),
            _ => {
                let copied: BTreeSet<ClipId> = self.picked(source).into_iter().collect();
                match ClipBoard::copy(&self.arrangement, &copied) {
                    Some(board) => SoundEdit::PasteClips {
                        board,
                        track: source.bool().then_some(track),
                        at: time(source),
                    },
                    None => SoundEdit::RemoveClips(vec![clip]),
                }
            }
        }
    }

    fn apply(&mut self, edit: &SoundEdit) {
        let mut edited = self.arrangement.clone();
        if edited.apply(edit).is_err() {
            return;
        }
        let mut ids = BTreeSet::new();
        for track in edited.tracks() {
            let mut end = 0.0;
            for clip in track.clips() {
                assert!(ids.insert(clip.id()), "{} is there twice", clip.id());
                assert!(clip.start() >= end - TOLERANCE, "clips overlap: {track:?}");
                let fades = clip.fade(ClipEdge::Start).length + clip.fade(ClipEdge::End).length;
                assert!(fades <= clip.length() + TOLERANCE, "fades overrun {clip:?}");
                end = clip.end();
            }
        }
        let saved = serde_json::to_string(&ArrangementFile::from_arrangement(&edited))
            .expect("the arrangement saves");
        let opened = serde_json::from_str::<ArrangementFile>(&saved)
            .expect("the file reads")
            .arrangement()
            .expect("a saved arrangement opens");
        for (track, reopened) in edited.tracks().iter().zip(opened.tracks()) {
            assert_eq!(track.clips().len(), reopened.clips().len());
            for (clip, reopened) in track.clips().iter().zip(reopened.clips()) {
                assert!((clip.start() - reopened.start()).abs() < TOLERANCE);
                assert!((clip.length() - reopened.length()).abs() < TOLERANCE);
            }
        }
        self.arrangement = edited;
    }
}

#[test]
fn any_edits_leave_an_arrangement_that_saves_and_opens() {
    Property::new()
        .cases(256)
        .steps(1..=40)
        .check_machine(Editing::default);
}
