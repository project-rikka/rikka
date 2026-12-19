use serde_json::{Value, json};
use twitter_core::{Poll, TweetId, UserId};

use crate::json::{number, owned};

pub const API_BASE: &str = "https://x.com/i/api";
pub const UPLOAD_URL: &str = "https://upload.x.com/1.1/media/upload.json";
pub const CARD_CREATE_URL: &str = "https://caps.x.com/v2/cards/create.json";
pub const CARD_VOTE_URL: &str = "https://caps.x.com/v2/capi/passthrough/1";
pub const UPLOAD_CHUNK: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormRequest {
    pub url: String,
    pub form: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Follow,
    Unfollow,
    Block,
    Unblock,
    Mute,
    Unmute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCategory {
    Image,
    Gif,
    Video,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Processing {
    Done,
    Waiting { seconds: u64, progress: Option<u64> },
    Failed(String),
}

fn form(path: &str, pairs: &[(&str, String)]) -> FormRequest {
    FormRequest {
        url: format!("{API_BASE}{path}"),
        form: pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect(),
    }
}

#[must_use]
pub fn relation(relation: Relation, user: UserId) -> FormRequest {
    let path = match relation {
        Relation::Follow => "/1.1/friendships/create.json",
        Relation::Unfollow => "/1.1/friendships/destroy.json",
        Relation::Block => "/1.1/blocks/create.json",
        Relation::Unblock => "/1.1/blocks/destroy.json",
        Relation::Mute => "/1.1/mutes/users/create.json",
        Relation::Unmute => "/1.1/mutes/users/destroy.json",
    };
    form(
        path,
        &[
            ("user_id", user.to_string()),
            ("include_profile_interstitial_type", "1".to_owned()),
            ("skip_status", "1".to_owned()),
        ],
    )
}

#[must_use]
pub fn pin(tweet: TweetId, pinned: bool) -> FormRequest {
    let path = if pinned {
        "/1.1/account/pin_tweet.json"
    } else {
        "/1.1/account/unpin_tweet.json"
    };
    form(path, &[("id", tweet.to_string())])
}

#[must_use]
pub fn media_metadata(media: &str, alt: &str) -> (String, Value) {
    (
        format!("{API_BASE}/1.1/media/metadata/create.json"),
        json!({ "media_id": media, "alt_text": { "text": alt } }),
    )
}

#[must_use]
pub fn poll_card(choices: &[String], minutes: u32) -> FormRequest {
    let mut card = serde_json::Map::new();
    card.insert(
        "twitter:card".to_owned(),
        json!(format!("poll{}choice_text_only", choices.len())),
    );
    card.insert("twitter:api:api:endpoint".to_owned(), json!("1"));
    card.insert("twitter:long:duration_minutes".to_owned(), json!(minutes));
    for (index, choice) in choices.iter().enumerate() {
        card.insert(
            format!("twitter:string:choice{}_label", index + 1),
            json!(choice),
        );
    }
    FormRequest {
        url: CARD_CREATE_URL.to_owned(),
        form: vec![("card_data".to_owned(), Value::Object(card).to_string())],
    }
}

#[must_use]
pub fn created_card(response: &Value) -> Option<String> {
    owned(response, &["card_uri"])
}

#[must_use]
pub fn poll_vote(poll: &Poll, tweet: TweetId, choice: usize) -> FormRequest {
    FormRequest {
        url: CARD_VOTE_URL.to_owned(),
        form: vec![
            ("twitter:string:card_uri".to_owned(), poll.card_uri.clone()),
            (
                "twitter:long:original_tweet_id".to_owned(),
                tweet.to_string(),
            ),
            (
                "twitter:string:response_card_name".to_owned(),
                poll.card_name.clone(),
            ),
            (
                "twitter:string:cards_platform".to_owned(),
                "Web-12".to_owned(),
            ),
            (
                "twitter:string:selected_choice".to_owned(),
                (choice + 1).to_string(),
            ),
        ],
    }
}

impl MediaCategory {
    #[must_use]
    pub fn from_mime(mime: &str) -> MediaCategory {
        if mime == "image/gif" {
            MediaCategory::Gif
        } else if mime.starts_with("video/") {
            MediaCategory::Video
        } else {
            MediaCategory::Image
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            MediaCategory::Image => "tweet_image",
            MediaCategory::Gif => "tweet_gif",
            MediaCategory::Video => "tweet_video",
        }
    }

    #[must_use]
    pub fn needs_processing(self) -> bool {
        !matches!(self, MediaCategory::Image)
    }
}

#[must_use]
pub fn upload_init(total_bytes: u64, mime: &str, category: MediaCategory) -> String {
    format!(
        "{UPLOAD_URL}?command=INIT&total_bytes={total_bytes}&media_type={}&media_category={}",
        crate::operation::encode_component(mime),
        category.name()
    )
}

#[must_use]
pub fn upload_append(media: &str, segment: usize) -> String {
    format!("{UPLOAD_URL}?command=APPEND&media_id={media}&segment_index={segment}")
}

#[must_use]
pub fn upload_finalize(media: &str) -> String {
    format!("{UPLOAD_URL}?command=FINALIZE&media_id={media}&allow_async=true")
}

#[must_use]
pub fn upload_status(media: &str) -> String {
    format!("{UPLOAD_URL}?command=STATUS&media_id={media}")
}

#[must_use]
pub fn uploaded_media(response: &Value) -> Option<String> {
    owned(response, &["media_id_string"])
        .or_else(|| number(response, &["media_id"]).map(|id| id.to_string()))
}

#[must_use]
pub fn processing(response: &Value) -> Processing {
    let Some(info) = response.get("processing_info") else {
        return Processing::Done;
    };
    match owned(info, &["state"]).as_deref() {
        Some("succeeded") | None => Processing::Done,
        Some("failed") => Processing::Failed(
            owned(info, &["error", "message"])
                .unwrap_or_else(|| "media processing failed".to_owned()),
        ),
        Some(_) => Processing::Waiting {
            seconds: number(info, &["check_after_secs"]).unwrap_or(1).max(1),
            progress: number(info, &["progress_percent"]),
        },
    }
}
