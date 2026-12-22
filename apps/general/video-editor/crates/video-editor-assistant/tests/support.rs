use std::time::Duration;

use serde_json::Value;
use video_editor_assistant::{Composed, EditOrder, Order, Provided, compose, order};
use video_editor_project::{Media, Picture, Project, Rate, Sound};

pub(crate) fn film(name: &str, seconds: u64) -> Media {
    Media::new(format!("/films/{name}.mp4"), Duration::from_secs(seconds))
        .with_picture(Picture {
            width: 1920,
            height: 1080,
            rate: Rate::PAL,
        })
        .with_sound(Sound {
            sample_rate: 48_000,
            channels: 2,
        })
}

pub(crate) fn change(input: Value) -> EditOrder {
    match order("edit", input).expect("a valid call") {
        Order::Edit(edit) => edit,
        other => panic!("an edit, not {other:?}"),
    }
}

pub(crate) fn composed(project: &Project, input: Value) -> Composed {
    composed_with(project, input, &Provided::default())
}

pub(crate) fn composed_with(project: &Project, input: Value, provided: &Provided) -> Composed {
    compose(project, 0, &change(input), provided).expect("composed")
}

pub(crate) fn refused(project: &Project, input: Value) -> String {
    compose(project, 0, &change(input), &Provided::default()).expect_err("refused")
}

pub(crate) fn provided(media: &[Media]) -> Provided {
    Provided {
        media: media
            .iter()
            .map(|media| (media.path().to_path_buf(), media.clone()))
            .collect(),
        ..Provided::default()
    }
}
