use rikka_app::prelude::*;
use rikka_format::format_duration;
use youtube_api::{Form, Video};

pub(crate) fn byline(video: &Video) -> String {
    [video.views.as_deref(), video.published.as_deref()]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" • ")
}

pub(crate) fn badge(video: &Video) -> Option<(Label, bool)> {
    match video.form {
        Form::Live => Some((tr!("youtube.video.live"), true)),
        Form::Upcoming => Some((tr!("youtube.video.upcoming"), false)),
        Form::Regular | Form::Short => video
            .length
            .map(|length| (Label::from(format_duration(length)), false)),
    }
}
