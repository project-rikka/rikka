use serde_json::json;
use video_editor_assistant::{ClipRef, Provided, order};
use video_editor_project::{
    Art, ClipId, MixField, PlacementField, Project, Property, Source, Stream, Streams,
};

use crate::support::{composed, composed_with, film, provided, refused};

fn laid(seconds: u64) -> (Project, Vec<ClipId>) {
    let media = [film("talk", seconds), film("broll", seconds)];
    let composed = composed_with(
        &Project::new(),
        json!({
            "name": "Rough cut",
            "steps": [{
                "op": "clip.lay",
                "at": 0,
                "excerpts": [
                    {"media": "/films/talk.mp4", "from": "1s", "to": "3s"},
                    {"media": "/films/broll.mp4", "from": 25, "to": 75},
                ]
            }]
        }),
        &provided(&media),
    );
    let clips = composed.selected.clone();
    (composed.project, clips)
}

#[test]
fn excerpts_lay_end_to_end_from_their_source_times() {
    let (project, clips) = laid(10);
    let spans: Vec<(i64, i64, i64)> = clips
        .iter()
        .map(|id| {
            let (_, clip) = project.locate(*id).expect("laid");
            (clip.start(), clip.length(), clip.source_in())
        })
        .collect();
    assert_eq!(spans, vec![(0, 50, 25), (50, 50, 25)]);
    assert_eq!(project.format().width, 1920);
}

#[test]
fn linked_sound_trims_with_its_picture_unless_alone() {
    let (project, clips) = laid(10);
    let detached = composed(
        &project,
        json!({"name": "Split sound", "steps": [{"op": "clip.detach", "clips": [clips[0].number()]}]}),
    )
    .project;
    let sound = detached
        .clips()
        .find(|(_, clip)| clip.streams() == Some(Streams::Sound))
        .map(|(_, clip)| clip.id())
        .expect("a sound clip");

    let together = composed(
        &detached,
        json!({"name": "Shorten", "steps": [{"op": "clip.trim", "clips": [clips[0].number()], "edge": "tail", "by": -10}]}),
    )
    .project;
    assert_eq!(together.locate(sound).expect("kept").1.end(), 40);

    let alone = composed(
        &detached,
        json!({"name": "L cut", "steps": [{"op": "clip.trim", "clips": [clips[0].number()], "edge": "tail", "by": -10, "alone": true}]}),
    )
    .project;
    assert_eq!(alone.locate(sound).expect("kept").1.end(), 50);
    assert_eq!(alone.sync_offsets().get(&sound).copied(), None);
}

#[test]
fn captions_share_one_layer_in_front() {
    let (project, _) = laid(10);
    let composed = composed(
        &project,
        json!({
            "name": "Captions",
            "steps": [{
                "op": "item.captions",
                "lines": [
                    {"text": "Hello", "from": 0, "to": 30},
                    {"text": "World", "from": 30, "to": 60},
                ]
            }]
        }),
    );
    let layers: Vec<usize> = composed
        .selected
        .iter()
        .map(|id| composed.project.locate(*id).expect("added").0)
        .collect();
    assert_eq!(layers, vec![1, 1]);
    let (_, first) = composed
        .project
        .locate(composed.selected[0])
        .expect("added");
    let Some(Art::Text { lettering, .. }) = first.art_at(0) else {
        panic!("a caption is text");
    };
    assert_eq!(lettering.text, "Hello");
    assert!(lettering.wrap_width.is_some());
}

#[test]
fn text_lands_where_asked_in_frame_pixels() {
    let (project, _) = laid(10);
    let composed = composed(
        &project,
        json!({
            "name": "Title",
            "steps": [{"op": "item.text", "text": "Title", "at": 0, "length": "2s", "position": [960, 900], "opacity": 50}]
        }),
    );
    let (_, clip) = composed
        .project
        .locate(composed.selected[0])
        .expect("added");
    let placement = clip.placement_at(0);
    assert_eq!((placement.x, placement.y), (0.0, 360.0));
    assert!((placement.opacity - 0.5).abs() < 1e-6);
    assert_eq!(clip.length(), 50);
}

#[test]
fn keys_convert_units_and_land_inside_the_clip() {
    let (project, clips) = laid(10);
    let id = clips[1];
    let composed = composed(
        &project,
        json!({
            "name": "Push in",
            "steps": [{"op": "animate.key", "clip": id.number(), "property": "zoom", "keys": [
                {"at": 50, "value": 100},
                {"at": 99, "value": 150, "ease": "ease"},
            ]}]
        }),
    );
    let (_, clip) = composed.project.locate(id).expect("kept");
    let property = Property::Placement(PlacementField::Zoom);
    assert!(clip.is_keyed(&property));
    assert!((clip.placement_at(99).zoom - 1.5).abs() < 1e-4);

    let outside = refused(
        &project,
        json!({"name": "x", "steps": [{"op": "animate.key", "clip": id.number(), "property": "zoom", "keys": [{"at": 10}]}]}),
    );
    assert!(outside.contains("lies outside"), "{outside}");
}

#[test]
fn ducking_keys_the_music_under_speech() {
    let media = [film("talk", 10), film("song", 20)];
    let built = composed_with(
        &Project::new(),
        json!({
            "name": "Lay",
            "steps": [
                {"op": "clip.lay", "at": 50, "layer": 0, "excerpts": [{"media": "/films/talk.mp4", "from": 0, "to": 50}]},
                {"op": "clip.lay", "at": 0, "layer": 2, "excerpts": [{"media": "/films/song.mp4", "from": 0, "to": 200, "streams": "sound"}]},
            ]
        }),
        &provided(&media),
    );
    let music = built
        .project
        .clips()
        .find(|(layer, _)| *layer == 2)
        .map(|(_, clip)| clip.id())
        .expect("music");
    let ducked = composed(
        &built.project,
        json!({"name": "Duck", "steps": [{"op": "sound.duck", "clips": [music.number()], "under_layers": [0], "by": -12, "ramp": 5}]}),
    )
    .project;
    let (_, clip) = ducked.locate(music).expect("kept");
    let volume = |frame| clip.mix_at(frame).expect("sound").volume;
    assert!((volume(20) - 1.0).abs() < 1e-3);
    assert!((volume(70) - 10f32.powf(-0.6)).abs() < 1e-3);
    assert!(clip.is_keyed(&Property::Mix(MixField::Volume)));
    assert!(ducked.carries(clip, Stream::Sound) && !ducked.carries(clip, Stream::Picture));
}

#[test]
fn normalising_sets_the_volume_from_the_measured_loudness() {
    let (project, clips) = laid(10);
    let mut given = Provided::default();
    given
        .loudness
        .insert(ClipRef::Id(clips[0].number()), Some(-20.0));
    let composed = composed_with(
        &project,
        json!({"name": "Level", "steps": [{"op": "sound.normalize", "clips": [clips[0].number()], "lufs": -14}]}),
        &given,
    );
    let (_, clip) = composed.project.locate(clips[0]).expect("kept");
    let volume = clip.treatment().expect("footage").mix.volume;
    assert!((volume - 10f32.powf(0.3)).abs() < 1e-3, "{volume}");
}

#[test]
fn effects_take_checked_params() {
    let (project, clips) = laid(10);
    let id = clips[0].number();
    let composed = composed(
        &project,
        json!({"name": "Blur", "steps": [{"op": "effect.add", "clips": [id], "effect": "gaussian_blur", "params": {"radius": 8}}]}),
    );
    let (_, clip) = composed.project.locate(clips[0]).expect("kept");
    assert_eq!(clip.effects().len(), 1);

    let refusal = order(
        "edit",
        json!({"name": "x", "steps": [{"op": "effect.add", "clips": [id], "effect": "gaussian_blur", "params": {"strength": 8}}]}),
    )
    .expect_err("unknown parameters are refused");
    assert!(refusal.contains("step 1"), "{refusal}");
    assert!(refusal.contains("is no parameter"), "{refusal}");
}

#[test]
fn transitions_go_on_the_cut_between_clips() {
    let (project, clips) = laid(10);
    let composed = composed(
        &project,
        json!({"name": "Dissolve", "steps": [{"op": "transition.set", "clips": [clips[1].number()], "edge": "head", "kind": "cross_dissolve", "length": 10}]}),
    );
    let (_, clip) = composed.project.locate(clips[1]).expect("kept");
    let transition = clip
        .transitions()
        .at(video_editor_project::Edge::Head)
        .expect("a transition");
    assert_eq!(transition.length(), 10);

    let refusal = refused(
        &project,
        json!({"name": "x", "steps": [{"op": "transition.set", "clips": [clips[1].number()], "edge": "head", "kind": "cross_dissolve", "direction": "up"}]}),
    );
    assert!(refusal.contains("takes no direction"), "{refusal}");
}

#[test]
fn unknown_clips_point_back_to_the_project() {
    let (project, _) = laid(10);
    let refusal = refused(
        &project,
        json!({"name": "x", "steps": [{"op": "clip.delete", "clips": ["c999"]}]}),
    );
    assert!(refusal.contains("there is no clip c999"), "{refusal}");
    assert!(matches!(
        project.clips().next().map(|(_, clip)| clip.source()),
        Some(Source::Footage { .. })
    ));
}

#[test]
fn one_call_names_clips_and_times_by_them() {
    let media = [film("talk", 10), film("broll", 10)];
    let built = composed_with(
        &Project::new(),
        json!({
            "name": "Opening",
            "steps": [
                {"op": "clip.lay", "excerpts": [
                    {"media": "/films/talk.mp4", "to": "2s", "as": "intro"},
                    {"media": "/films/broll.mp4", "to": "4s", "as": "main"},
                ]},
                {"op": "transition.set", "clips": ["main"], "edge": "head", "kind": "cross_dissolve"},
                {"op": "item.text", "text": "Kyoto", "at": "main.start", "until": "main.end", "as": "title"},
                {"op": "animate.preset", "clips": ["title"], "way": "in", "kind": "fade"},
                {"op": "clip.copy", "clips": ["title"], "at": "intro.start", "as": "early"},
                {"op": "item.set", "clips": ["title", "early"], "color": "#ff0000"},
                {"op": "timeline.format", "width": 1080, "height": 1920},
            ]
        }),
        &provided(&media),
    );
    let mut titles: Vec<(i64, i64)> = built
        .project
        .clips()
        .filter(|(_, clip)| matches!(clip.art_at(clip.start()), Some(Art::Text { .. })))
        .map(|(_, clip)| (clip.start(), clip.length()))
        .collect();
    titles.sort_unstable();
    assert_eq!(titles, [(0, 100), (50, 100)]);
    assert_eq!(built.project.format().height, 1920);
    assert!(built.changed.contains(&50), "{:?}", built.changed);

    let refusal = refused(
        &built.project,
        json!({"name": "x", "steps": [{"op": "clip.delete", "clips": ["title"]}]}),
    );
    assert!(refusal.contains("no earlier step"), "{refusal}");
}

#[test]
fn pasting_gives_a_clip_anothers_look() {
    let (project, clips) = laid(10);
    let ids: Vec<u64> = clips.iter().map(|id| id.number()).collect();
    let built = composed(
        &project,
        json!({"name": "Match", "steps": [
            {"op": "effect.add", "clips": [ids[0]], "effect": "gaussian_blur"},
            {"op": "item.set", "clips": [ids[0]], "zoom": 150},
            {"op": "clip.paste", "from": ids[0], "clips": [ids[1]], "attributes": ["effects"]},
        ]}),
    );
    let (_, clip) = built.project.locate(clips[1]).expect("kept");
    assert_eq!(clip.effects().len(), 1);
    assert_eq!(clip.placement_at(clip.start()).zoom, 1.0);
}
