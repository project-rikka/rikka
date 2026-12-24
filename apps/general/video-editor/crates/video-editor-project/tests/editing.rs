use std::collections::HashSet;

use rikka_test_property::{Property as Check, Source as Random, StateMachine};
use video_editor_project::{
    ClipId, Document, EXTENSION, Edge, Edit, EditPoint, Excerpt, Format, Marker, MarkerChange,
    MarkerScope, Placing, Point, Project, Rate, Source, Streams, Switch, Transition,
    TransitionFamily, save,
};

use crate::support::{film, song, square};

const FARTHEST_LAYER: usize = 5;

struct Editing {
    project: Project,
}

fn frame(source: &mut Random) -> i64 {
    match source.below(24) {
        0 => source.int::<i64>(..),
        _ => source.int(-20..=600_i64),
    }
}

fn far_layer(source: &mut Random) -> usize {
    match source.below(24) {
        0 => source.int::<usize>(..),
        _ => source.below(FARTHEST_LAYER),
    }
}

fn step(source: &mut Random) -> i64 {
    match source.below(24) {
        0 => source.int::<i64>(..),
        _ => source.int(-120..=120_i64),
    }
}

impl Editing {
    fn clips(&self, source: &mut Random) -> Vec<ClipId> {
        let all: Vec<ClipId> = self.project.clips().map(|(_, clip)| clip.id()).collect();
        if all.is_empty() {
            return Vec::new();
        }
        source.vec(0..=3, |source| source.pick(&all))
    }

    fn edit_points(&self, source: &mut Random) -> Vec<EditPoint> {
        self.clips(source)
            .into_iter()
            .map(|clip| match source.bool() {
                true => EditPoint::head(clip),
                false => EditPoint::tail(clip),
            })
            .collect()
    }

    fn placement(&self, source: &mut Random) -> Edit {
        let layer = far_layer(source);
        let at = frame(source);
        let media = match source.bool() {
            true => film(source.pick(&["a", "b"]), 4),
            false => song("c", 6),
        };
        match source.below(4) {
            0 => Edit::Place {
                media: vec![media],
                at,
                layer,
            },
            1 => Edit::Insert {
                item: square(40.0).into(),
                at,
                length: frame(source),
                layer,
            },
            2 => Edit::Paste {
                pieces: self.project.pieces(&self.clips(source)),
                at,
                layer,
            },
            _ => {
                let start = source.int(0..=99_i64);
                Edit::Lay {
                    excerpts: vec![Excerpt {
                        media,
                        source: start..start + source.int(1..=60_i64),
                        streams: source.pick(&[Streams::Both, Streams::Sound]),
                    }],
                    at,
                    layer,
                    placing: source.pick(&[Placing::Overwrite, Placing::Insert]),
                }
            }
        }
    }

    fn retiming(&self, source: &mut Random) -> Edit {
        let clips = self.clips(source);
        let edge = source.pick(&[Edge::Head, Edge::Tail]);
        let by = step(source);
        match source.below(10) {
            0 => Edit::Move {
                clips,
                by,
                across: source.int(-2..=2_i32),
            },
            1 => Edit::Trim { clips, edge, by },
            2 => Edit::Slip { clips, by },
            3 => Edit::RippleTrim { clips, edge, by },
            4 => Edit::Roll {
                edit_points: self.edit_points(source),
                by,
            },
            5 => Edit::Slide { clips, by },
            6 => {
                let from = frame(source);
                Edit::Extract(from..from.saturating_add(step(source)))
            }
            7 => Edit::Split {
                clips,
                at: frame(source),
            },
            8 => Edit::Delete(clips),
            _ => Edit::RippleDelete(clips),
        }
    }

    fn arranging(&self, source: &mut Random) -> Edit {
        let clips = self.clips(source);
        match source.below(9) {
            0 => Edit::Detach(clips),
            1 => Edit::Link(clips),
            2 => Edit::Unlink(clips),
            3 => Edit::Set {
                layer: far_layer(source),
                switch: source.pick(&[Switch::Shown, Switch::Locked]),
                on: source.bool(),
            },
            4 => Edit::Mark {
                point: source.pick(&[Point::In, Point::Out]),
                at: frame(source),
            },
            5 => Edit::Marker {
                on: match clips.first() {
                    Some(&clip) if source.bool() => MarkerScope::Clip(clip),
                    _ => MarkerScope::Timeline,
                },
                change: MarkerChange::Add(Marker::new(frame(source))),
            },
            6 => Edit::Reformat(Format {
                rate: source.pick(&[Rate::PAL, Rate::NTSC_VIDEO, Rate::FILM]),
                width: 1280,
                height: 720,
            }),
            _ => {
                let kinds: Vec<_> = TransitionFamily::ALL
                    .into_iter()
                    .flat_map(TransitionFamily::kinds)
                    .collect();
                let kind = source.pick(&kinds);
                Edit::Transitions {
                    edit_points: self.edit_points(source),
                    transition: source
                        .chance(0.8)
                        .then(|| Transition::new(kind, self.project.rate())),
                }
            }
        }
    }
}

fn assert_sound(project: &Project, after: &Edit) {
    let mut ids = HashSet::new();
    for (index, layer) in project.layers().iter().enumerate() {
        let mut end = 0;
        for clip in layer.clips() {
            let told = || format!("layer {index}, {:?} after {after:?}", clip.id());
            assert!(ids.insert(clip.id()), "one id twice: {}", told());
            assert!(clip.end() > clip.start(), "empty clip: {}", told());
            assert!(clip.start() >= end, "overlapping clips: {}", told());
            end = clip.end();
            if let Source::Footage {
                media, source_in, ..
            } = clip.source()
            {
                let frames = project.media_frames(*media);
                let span = clip.end() - clip.start();
                assert!(*source_in >= 0, "reads before its footage: {}", told());
                assert!(
                    source_in + span <= frames + 1,
                    "reads {source_in}+{span} of {frames} frames: {}",
                    told()
                );
            }
        }
    }
    assert!(project.end() <= Project::LONGEST);
}

impl StateMachine for Editing {
    type Operation = Edit;

    fn operation(&self, source: &mut Random) -> Edit {
        match source.below(8) {
            0..=2 => self.placement(source),
            3..=5 => self.retiming(source),
            _ => self.arranging(source),
        }
    }

    fn apply(&mut self, edit: &Edit) {
        if let Ok((project, applied)) = self.project.apply(edit) {
            assert_sound(&project, edit);
            for id in applied.selected.into_iter().flatten() {
                assert!(project.locate(id).is_some(), "selects nothing: {edit:?}");
            }
            self.project = project;
        }
    }
}

#[test]
fn any_edits_keep_the_timeline_sound() {
    Check::new()
        .cases(256)
        .steps(1..=40)
        .check_machine(|| Editing {
            project: Project::new(),
        });
}

#[test]
fn edited_projects_survive_the_file() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join(format!("project.{EXTENSION}"));
    Check::new().cases(96).check(
        |source| {
            let mut editing = Editing {
                project: Project::new(),
            };
            for _ in 0..source.int(1..=24_usize) {
                let edit = editing.operation(source);
                if let Ok((project, _)) = editing.project.apply(&edit) {
                    editing.project = project;
                }
            }
            editing.project
        },
        |project| {
            save(&project, &path).expect("saving");
            let saved = std::fs::read(&path).expect("the saved file");
            let opened = Document::open(&path).expect("opening what was saved");
            save(opened.project(), &path).expect("saving again");
            let again = std::fs::read(&path).expect("the file saved again");
            assert_eq!(
                String::from_utf8_lossy(&saved),
                String::from_utf8_lossy(&again)
            );
        },
    );
}
