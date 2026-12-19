use std::time::Duration;

use serde_json::Value;
use twitter_core::{Media, MediaKind, Variant};

use crate::json::{array, flag, number, owned, text};

pub(crate) fn media(items: &[Value]) -> Vec<Media> {
    items.iter().filter_map(one).collect()
}

fn picture_name(url: &str) -> String {
    let file = url.rsplit('/').next().unwrap_or(url);
    file.split_once('.')
        .map_or(file, |(stem, _)| stem)
        .to_owned()
}

fn one(item: &Value) -> Option<Media> {
    let picture = owned(item, &["media_url_https"])?;
    let variants = || {
        array(item, &["video_info", "variants"])
            .iter()
            .filter_map(|variant| {
                Some(Variant {
                    url: owned(variant, &["url"])?,
                    content_type: owned(variant, &["content_type"]).unwrap_or_default(),
                    bitrate: number(variant, &["bitrate"])
                        .and_then(|rate| u32::try_from(rate).ok()),
                })
            })
            .collect::<Vec<_>>()
    };
    let kind = match text(item, &["type"]).unwrap_or("photo") {
        "video" => MediaKind::Video {
            duration: number(item, &["video_info", "duration_millis"]).map(Duration::from_millis),
            variants: variants(),
        },
        "animated_gif" => MediaKind::Gif {
            variants: variants(),
        },
        _ => MediaKind::Photo,
    };
    let warned = ["adult_content", "graphic_violence", "other"]
        .iter()
        .any(|reason| flag(item, &["sensitive_media_warning", reason]));
    Some(Media {
        key: owned(item, &["id_str"])
            .or_else(|| owned(item, &["media_key"]))
            .unwrap_or_else(|| picture_name(&picture)),
        kind,
        picture,
        width: number(item, &["original_info", "width"]).unwrap_or(0) as u32,
        height: number(item, &["original_info", "height"]).unwrap_or(0) as u32,
        alt: owned(item, &["ext_alt_text"]),
        sensitive: warned || flag(item, &["possibly_sensitive"]),
    })
}
