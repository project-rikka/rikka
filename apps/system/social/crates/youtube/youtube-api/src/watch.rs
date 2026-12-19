use std::time::Duration;

use rikka_innertube::Walk;
use serde_json::Value;

use crate::items::{self, clock, continuation_token, text, thumbnails, verified};
use crate::model::{
    ChannelId, ChannelRef, Chapter, Continuation, Endpoint, Owner, PlaylistId, Queue, Rating,
    VideoId, Watch,
};
use crate::rich::Rich;

const COMMENTS_SECTION: &str = "comment-item-section";
const COMMENTS_PANEL: &str = "engagement-panel-comments-section";
const CHAPTER_PANELS: &[&str] = &[
    "engagement-panel-macro-markers-description-chapters",
    "engagement-panel-macro-markers-auto-chapters",
];
const LEAST_DESCRIBED_CHAPTERS: usize = 3;

pub(crate) fn watch(answer: &Value, id: &VideoId) -> Watch {
    let results = answer
        .at(&[
            "contents",
            "twoColumnWatchNextResults",
            "results",
            "results",
            "contents",
        ])
        .cloned()
        .unwrap_or(Value::Null);
    let primary = results.first("videoPrimaryInfoRenderer");
    let secondary = results.first("videoSecondaryInfoRenderer");
    let counts = primary.and_then(|primary| primary.at(&["viewCount", "videoViewCountRenderer"]));
    let description = secondary
        .and_then(|secondary| secondary.get("attributedDescription"))
        .and_then(Rich::from_attributed)
        .or_else(|| {
            secondary
                .and_then(|secondary| secondary.get("description"))
                .and_then(Rich::from_runs)
        })
        .unwrap_or_default();
    let mut chapters = panel_chapters(answer);
    if chapters.is_empty() {
        chapters = described_chapters(&description.text);
    }
    let related = answer
        .at(&[
            "contents",
            "twoColumnWatchNextResults",
            "secondaryResults",
            "secondaryResults",
        ])
        .map(|related| items::page(related, Endpoint::Next))
        .unwrap_or_default();
    Watch {
        id: id.clone(),
        title: text(primary.and_then(|primary| primary.get("title"))).unwrap_or_default(),
        views: text(counts.and_then(|counts| counts.get("viewCount"))),
        short_views: text(counts.and_then(|counts| counts.get("shortViewCount"))),
        date: text(primary.and_then(|primary| primary.get("dateText"))),
        relative_date: text(primary.and_then(|primary| primary.get("relativeDateText"))),
        likes: primary.and_then(likes),
        rating: rating(answer),
        owner: secondary.and_then(owner),
        description,
        chapters,
        comments: comments(&results),
        comment_count: comment_count(answer),
        related,
        queue: queue(answer),
        live: counts
            .and_then(|counts| counts.at(&["isLive"]))
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

fn likes(primary: &Value) -> Option<String> {
    primary
        .first("likeButtonViewModel")
        .and_then(|like| like.first("defaultButtonViewModel"))
        .and_then(|button| button.text_at(&["buttonViewModel", "title"]))
        .map(str::to_owned)
        .filter(|likes| likes.chars().any(|c| c.is_ascii_digit()))
}

fn rating(answer: &Value) -> Rating {
    match answer
        .first("likeStatusEntity")
        .and_then(|entity| entity.text_at(&["likeStatus"]))
    {
        Some("LIKE") => Rating::Like,
        Some("DISLIKE") => Rating::Dislike,
        _ => Rating::Indifferent,
    }
}

fn owner(secondary: &Value) -> Option<Owner> {
    let renderer = secondary.at(&["owner", "videoOwnerRenderer"])?;
    let id = renderer
        .text_at(&["navigationEndpoint", "browseEndpoint", "browseId"])
        .or_else(|| {
            renderer.text_at(&[
                "title",
                "runs",
                "0",
                "navigationEndpoint",
                "browseEndpoint",
                "browseId",
            ])
        })
        .map(ChannelId::new);
    let subscribed = secondary
        .first("subscribeButtonRenderer")
        .and_then(|button| button.at(&["subscribed"]))
        .or_else(|| secondary.first("subscribed"))
        .and_then(Value::as_bool);
    Some(Owner {
        channel: ChannelRef {
            id,
            name: text(renderer.get("title")).unwrap_or_default(),
            avatar: thumbnails(renderer.get("thumbnail")),
            verified: verified(renderer.get("badges")),
        },
        subscribers: text(renderer.get("subscriberCountText")),
        subscribed,
    })
}

fn comments(results: &Value) -> Option<Continuation> {
    results
        .every("itemSectionRenderer")
        .into_iter()
        .find(|section| section.text_at(&["sectionIdentifier"]) == Some(COMMENTS_SECTION))
        .and_then(|section| section.first("continuationItemRenderer"))
        .and_then(continuation_token)
        .map(|token| Continuation {
            endpoint: Endpoint::Next,
            token,
        })
}

fn panels(answer: &Value) -> impl Iterator<Item = &Value> {
    answer
        .list(&["engagementPanels"])
        .iter()
        .filter_map(|panel| panel.get("engagementPanelSectionListRenderer"))
}

fn panel_id(panel: &Value) -> Option<&str> {
    panel
        .text_at(&["panelIdentifier"])
        .or_else(|| panel.text_at(&["targetId"]))
}

fn comment_count(answer: &Value) -> Option<String> {
    panels(answer)
        .find(|panel| panel_id(panel) == Some(COMMENTS_PANEL))
        .and_then(|panel| {
            text(panel.at(&[
                "header",
                "engagementPanelTitleHeaderRenderer",
                "contextualInfo",
            ]))
        })
}

fn panel_chapters(answer: &Value) -> Vec<Chapter> {
    CHAPTER_PANELS
        .iter()
        .find_map(|wanted| {
            let panel = panels(answer).find(|panel| panel_id(panel) == Some(*wanted))?;
            let chapters: Vec<Chapter> = panel
                .every("macroMarkersListItemRenderer")
                .into_iter()
                .filter_map(|marker| {
                    Some(Chapter {
                        title: text(marker.get("title"))?,
                        start: text(marker.get("timeDescription"))
                            .as_deref()
                            .and_then(clock)?,
                        thumbnails: thumbnails(marker.get("thumbnail")),
                    })
                })
                .collect();
            (!chapters.is_empty()).then_some(chapters)
        })
        .unwrap_or_default()
}

pub(crate) fn described_chapters(description: &str) -> Vec<Chapter> {
    let chapters: Vec<Chapter> = description
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let (stamp, title) = line.split_once(char::is_whitespace)?;
            let start = clock(stamp.trim_matches(|c: char| c == '(' || c == ')' || c == '['))?;
            let title = title
                .trim_start_matches(|c: char| c == '-' || c == '–' || c == ':' || c.is_whitespace())
                .trim();
            (!title.is_empty()).then(|| Chapter {
                title: title.to_owned(),
                start,
                thumbnails: Default::default(),
            })
        })
        .collect();
    let ordered = chapters
        .windows(2)
        .all(|pair| pair[0].start < pair[1].start);
    let opens = chapters.first().map(|chapter| chapter.start) == Some(Duration::ZERO);
    match chapters.len() >= LEAST_DESCRIBED_CHAPTERS && ordered && opens {
        true => chapters,
        false => Vec::new(),
    }
}

fn queue(answer: &Value) -> Option<Queue> {
    let playlist = answer.at(&[
        "contents",
        "twoColumnWatchNextResults",
        "playlist",
        "playlist",
    ])?;
    let videos = items::page(playlist.get("contents")?, Endpoint::Next)
        .videos()
        .cloned()
        .collect();
    Some(Queue {
        id: PlaylistId::new(playlist.text_at(&["playlistId"])?),
        title: text(playlist.get("title")).unwrap_or_default(),
        videos,
        current: playlist
            .at(&["currentIndex"])
            .and_then(Value::as_u64)
            .map(|index| index as usize),
    })
}

impl Watch {
    #[must_use]
    pub fn from_response(answer: &Value, id: &VideoId) -> Watch {
        watch(answer, id)
    }
}
