use std::ops::Range;
use std::time::Duration;

use rikka_net::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use youtube_api::VideoId;

const SERVER: &str = "https://sponsor.ajay.app";
const PREFIX: usize = 4;
const PATIENCE: Duration = Duration::from_secs(10);
const SKIP_MARGIN: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Sponsor,
    SelfPromotion,
    Interaction,
    Intro,
    Outro,
    Preview,
    Filler,
    OffTopicMusic,
    Highlight,
}

impl Category {
    pub const ALL: [Category; 9] = [
        Category::Sponsor,
        Category::SelfPromotion,
        Category::Interaction,
        Category::Intro,
        Category::Outro,
        Category::Preview,
        Category::Filler,
        Category::OffTopicMusic,
        Category::Highlight,
    ];

    #[must_use]
    pub fn slug(self) -> &'static str {
        match self {
            Category::Sponsor => "sponsor",
            Category::SelfPromotion => "selfpromo",
            Category::Interaction => "interaction",
            Category::Intro => "intro",
            Category::Outro => "outro",
            Category::Preview => "preview",
            Category::Filler => "filler",
            Category::OffTopicMusic => "music_offtopic",
            Category::Highlight => "poi_highlight",
        }
    }

    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Category> {
        Category::ALL
            .into_iter()
            .find(|category| category.slug() == slug)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Skip,
    Mute,
    Full,
    Highlight,
}

impl Action {
    fn from_slug(slug: &str) -> Option<Action> {
        match slug {
            "skip" => Some(Action::Skip),
            "mute" => Some(Action::Mute),
            "full" => Some(Action::Full),
            "poi" => Some(Action::Highlight),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Segment {
    pub id: String,
    pub category: Category,
    pub action: Action,
    pub span: Range<Duration>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Segments(Vec<Segment>);

impl Segments {
    #[must_use]
    pub fn all(&self) -> &[Segment] {
        &self.0
    }

    pub fn skippable_at(
        &self,
        position: Duration,
        mut skips: impl FnMut(Category) -> bool,
    ) -> Option<&Segment> {
        self.0.iter().find(|segment| {
            segment.action == Action::Skip
                && skips(segment.category)
                && segment.span.start <= position
                && position + SKIP_MARGIN < segment.span.end
        })
    }

    #[must_use]
    pub fn highlight(&self) -> Option<&Segment> {
        self.0
            .iter()
            .find(|segment| segment.action == Action::Highlight)
    }

    pub fn from_answer(video: &VideoId, answer: &[u8]) -> Result<Segments, Error> {
        let videos = serde_json::from_slice::<Vec<Answered>>(answer)
            .map_err(|error| Error::Unreadable(error.to_string()))?;
        let mut segments: Vec<Segment> = videos
            .into_iter()
            .filter(|answered| answered.video == video.as_str())
            .flat_map(|answered| answered.segments)
            .filter_map(|segment| {
                let [start, end] = segment.segment;
                let start = Duration::try_from_secs_f64(start.max(0.0)).ok()?;
                let end = Duration::try_from_secs_f64(end.max(0.0)).ok()?;
                let action = Action::from_slug(&segment.action)?;
                let category = Category::from_slug(&segment.category)?;
                (end > start || action == Action::Highlight).then_some(Segment {
                    id: segment.id,
                    category,
                    action,
                    span: start..end,
                })
            })
            .collect();
        segments.sort_by_key(|segment| segment.span.start);
        Ok(Segments(segments))
    }
}

#[derive(Deserialize)]
struct Answered {
    #[serde(rename = "videoID")]
    video: String,
    segments: Vec<Answer>,
}

#[derive(Deserialize)]
struct Answer {
    category: String,
    #[serde(rename = "actionType")]
    action: String,
    segment: [f64; 2],
    #[serde(rename = "UUID")]
    id: String,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("SponsorBlock is unreachable: {0}")]
    Unreachable(String),

    #[error("SponsorBlock answered {0}")]
    Status(u16),

    #[error("unexpected SponsorBlock answer: {0}")]
    Unreadable(String),
}

#[derive(Clone, Debug)]
pub struct SponsorBlock {
    http: Client,
}

impl Default for SponsorBlock {
    fn default() -> SponsorBlock {
        SponsorBlock::new()
    }
}

impl SponsorBlock {
    #[must_use]
    pub fn new() -> SponsorBlock {
        SponsorBlock {
            http: Client::builder()
                .timeout(PATIENCE)
                .build()
                .unwrap_or_default(),
        }
    }

    pub async fn segments(&self, video: &VideoId) -> Result<Segments, Error> {
        let digest = rikka_types::hex::encode(Sha256::digest(video.as_str().as_bytes()));
        let categories = format!(
            "[{}]",
            Category::ALL
                .iter()
                .map(|category| format!("\"{}\"", category.slug()))
                .collect::<Vec<_>>()
                .join(",")
        );
        let response = self
            .http
            .get(format!("{SERVER}/api/skipSegments/{}", &digest[..PREFIX]))
            .query(&[
                ("categories", categories.as_str()),
                ("actionTypes", r#"["skip","mute","full","poi"]"#),
            ])
            .send()
            .await
            .map_err(|error| Error::Unreachable(error.to_string()))?;
        let status = response.status().as_u16();
        if status == 404 {
            return Ok(Segments::default());
        }
        if !(200..300).contains(&status) {
            return Err(Error::Status(status));
        }
        let body = response
            .bytes()
            .await
            .map_err(|error| Error::Unreachable(error.to_string()))?;
        Segments::from_answer(video, &body)
    }

    pub async fn viewed(&self, segment: &Segment) -> Result<(), Error> {
        let response = self
            .http
            .post(format!("{SERVER}/api/viewedVideoSponsorTime"))
            .query(&[("UUID", segment.id.as_str())])
            .send()
            .await
            .map_err(|error| Error::Unreachable(error.to_string()))?;
        let status = response.status().as_u16();
        match (200..300).contains(&status) {
            true => Ok(()),
            false => Err(Error::Status(status)),
        }
    }
}
