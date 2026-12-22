use serde_json::json;
use video_editor_assistant::{
    Change, ClipRef, EditStep, Order, SubtitleFormat, Time, captions, order,
};
use video_editor_project::Edge;

#[test]
fn edit_steps_read_times_clips_and_choices() {
    let Order::Edit(edit) = order(
        "edit",
        json!({
            "name": "Tighten",
            "steps": [
                {"op": "clip.trim", "clips": ["c4", 5, "intro"], "edge": "tail", "by": "-0.5s", "ripple": true},
                {"op": "clip.split", "at": "00:00:01:12"},
                {"op": "clip.move", "clips": "c4", "to": "intro.end"},
            ],
            "view": {"cuts": true},
        }),
    )
    .expect("parsed") else {
        panic!("an edit");
    };
    assert_eq!(edit.name, "Tighten");
    assert!(edit.view.is_some_and(|view| view.frames.is_some()));
    match &edit.steps[0].changes[0] {
        Change::Edit(EditStep::Trim {
            targets, ripple, ..
        }) => {
            assert_eq!(
                targets.clips,
                [
                    ClipRef::Id(4),
                    ClipRef::Id(5),
                    ClipRef::Label("intro".into())
                ]
            );
            assert!(ripple);
        }
        other => panic!("{other:?}"),
    }
    match &edit.steps[1].changes[0] {
        Change::Edit(EditStep::Split { targets, at }) => {
            assert!(targets.is_none());
            assert_eq!(*at, Time::Timecode("00:00:01:12".to_owned()));
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        &edit.steps[2].changes[0],
        Change::Edit(EditStep::Move { shift: Some(video_editor_assistant::Shift::To(Time::Clip(clip, Edge::Tail))), .. })
            if *clip == ClipRef::Label("intro".into())
    ));
}

#[test]
fn mistakes_are_refused_with_the_valid_choices() {
    let step = |step: serde_json::Value| json!({"name": "x", "steps": [step]});
    let cases = [
        ("edit", step(json!({"op": "clip.cut"})), "there is no op"),
        (
            "edit",
            step(json!({"op": "clip.delete", "clips": ["c1"], "ripples": true})),
            "`ripples` is no field here",
        ),
        (
            "edit",
            step(json!({"op": "clip.split", "at": "soon"})),
            "is no time",
        ),
        (
            "edit",
            step(
                json!({"op": "transition.set", "clips": ["c1"], "edge": "head", "kind": "disolve"}),
            ),
            "there is no transition \"disolve\"",
        ),
        (
            "edit",
            json!({"name": " ", "steps": [{"op": "clip.detach", "clips": [1]}]}),
            "is empty",
        ),
        ("view", json!({"at": ["1s"], "cuts": true}), "not both"),
        ("save", json!({"path": "/tmp/cut.mp4"}), ".rcut"),
        (
            "media",
            json!({"paths": ["films/a.mp4"]}),
            "no absolute path",
        ),
        (
            "export",
            json!({"target": "captions", "path": "/tmp/a.txt"}),
            ".srt or .vtt",
        ),
    ];
    for (tool, input, reason) in cases {
        let refusal = order(tool, input).expect_err("refused");
        assert!(refusal.contains(reason), "{tool}: {refusal}");
    }
}

#[test]
fn subtitle_files_read_with_or_without_numbers_and_tags() {
    let srt = "1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Hello</i>\r\nthere\r\n\r\n2\r\n00:01:00,000 --> 00:01:02,000\r\nBye\r\n";
    let vtt = "WEBVTT\n\n00:01.500 --> 00:03.000 align:start\nHello\nthere\n\n01:00.000 --> 01:02.000\nBye\n";
    for text in [srt, vtt] {
        let read = captions(text).expect("two captions");
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].text, "Hello\nthere");
        assert_eq!(read[0].from, Time::Seconds(1.5));
        assert_eq!(read[1].to, Time::Seconds(62.0));
    }
    assert!(captions("nothing timed").is_err());
    assert!(SubtitleFormat::for_path("a.SRT".as_ref()).is_ok());
}
