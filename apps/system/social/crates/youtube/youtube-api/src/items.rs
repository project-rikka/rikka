use std::time::Duration;

use rikka_innertube::Walk;
use serde_json::Value;

use crate::model::{
    ChannelCard, ChannelId, ChannelRef, Continuation, Endpoint, Entry, Form, Item, Page,
    PlaylistCard, PlaylistId, Shelf, Thumbnail, Thumbnails, Video, VideoId,
};

const ADS: &[&str] = &[
    "adSlotRenderer",
    "promotedSparklesWebRenderer",
    "promotedSparklesTextSearchRenderer",
    "promotedVideoRenderer",
    "compactPromotedVideoRenderer",
    "searchPyvRenderer",
    "displayAdRenderer",
    "inFeedAdLayoutRenderer",
    "bannerPromoRenderer",
    "statementBannerRenderer",
    "brandVideoShelfRenderer",
    "brandVideoSingletonRenderer",
    "movieRenderer",
    "primetimePromoRenderer",
    "mealbarPromoRenderer",
    "playerLegacyDesktopWatchAdsRenderer",
];

const CHROME: &[&str] = &[
    "frameworkUpdates",
    "topbar",
    "desktopTopbar",
    "header",
    "engagementPanels",
    "playerOverlays",
    "menu",
    "menuButton",
    "endScreen",
    "sidebar",
    "responseContext",
    "overlay",
];

pub(crate) fn page(answer: &Value, endpoint: Endpoint) -> Page {
    let mut gathered = Gathered::new(endpoint);
    gathered.walk(answer);
    gathered.into_page()
}

struct Gathered {
    endpoint: Endpoint,
    entries: Vec<Entry>,
    continuation: Option<Continuation>,
}

impl Gathered {
    fn new(endpoint: Endpoint) -> Gathered {
        Gathered {
            endpoint,
            entries: Vec::new(),
            continuation: None,
        }
    }

    fn into_page(self) -> Page {
        Page {
            entries: self.entries,
            continuation: self.continuation,
        }
    }

    fn push(&mut self, item: Option<Item>) {
        if let Some(item) = item {
            self.entries.push(Entry::Item(item));
        }
    }

    fn walk(&mut self, node: &Value) {
        match node {
            Value::Object(map) => {
                for (key, value) in map {
                    self.visit(key, value);
                }
            }
            Value::Array(items) => items.iter().for_each(|item| self.walk(item)),
            _ => {}
        }
    }

    fn visit(&mut self, key: &str, value: &Value) {
        if ADS.contains(&key) || CHROME.contains(&key) {
            return;
        }
        match key {
            "videoRenderer"
            | "compactVideoRenderer"
            | "gridVideoRenderer"
            | "videoWithContextRenderer"
            | "playlistVideoRenderer"
            | "playlistPanelVideoRenderer" => self.push(video_renderer(value).map(Item::Video)),
            "reelItemRenderer" => self.push(reel_item(value).map(Item::Video)),
            "shortsLockupViewModel" => self.push(shorts_lockup(value).map(Item::Video)),
            "lockupViewModel" => self.push(lockup(value)),
            "channelRenderer" | "gridChannelRenderer" => {
                self.push(channel_renderer(value).map(Item::Channel));
            }
            "playlistRenderer"
            | "gridPlaylistRenderer"
            | "compactPlaylistRenderer"
            | "radioRenderer"
            | "compactRadioRenderer" => {
                self.push(playlist_renderer(value).map(Item::Playlist));
            }
            "reelShelfRenderer"
            | "richShelfRenderer"
            | "shelfRenderer"
            | "gridShelfViewModel"
            | "horizontalCardListRenderer" => self.shelf(value),
            "continuationItemRenderer" => {
                if let Some(token) = continuation_token(value) {
                    self.continue_with(token);
                }
            }
            "continuationItemViewModel" => {
                if let Some(token) = value
                    .get("continuationCommand")
                    .and_then(|command| command.first("token"))
                    .and_then(Value::as_str)
                {
                    self.continue_with(token.to_owned());
                }
            }
            "nextContinuationData" => {
                if let Some(token) = value.text_at(&["continuation"]) {
                    self.continue_with(token.to_owned());
                }
            }
            _ => self.walk(value),
        }
    }

    fn continue_with(&mut self, token: String) {
        self.continuation = Some(Continuation {
            endpoint: self.endpoint,
            token,
        });
    }

    fn shelf(&mut self, value: &Value) {
        let mut inner = Gathered::new(self.endpoint);
        for key in ["contents", "content", "items", "cards"] {
            if let Some(content) = value.get(key) {
                inner.walk(content);
            }
        }
        let items: Vec<Item> = inner
            .entries
            .into_iter()
            .flat_map(|entry| match entry {
                Entry::Item(item) => vec![item],
                Entry::Shelf(shelf) => shelf.items,
            })
            .collect();
        if items.is_empty() {
            return;
        }
        let title = shelf_title(value).unwrap_or_default();
        self.entries.push(Entry::Shelf(Shelf { title, items }));
    }
}

fn shelf_title(value: &Value) -> Option<String> {
    value
        .message(&["title"])
        .or_else(|| {
            value
                .text_at(&["header", "sectionHeaderViewModel", "headline", "content"])
                .map(str::to_owned)
        })
        .or_else(|| value.message(&["header", "richListHeaderRenderer", "title"]))
        .map(|title| title.trim().to_owned())
        .filter(|title| !title.is_empty())
}

pub(crate) fn continuation_token(value: &Value) -> Option<String> {
    value
        .text_at(&["continuationEndpoint", "continuationCommand", "token"])
        .or_else(|| {
            value.text_at(&[
                "button",
                "buttonRenderer",
                "command",
                "continuationCommand",
                "token",
            ])
        })
        .or_else(|| {
            value
                .first("continuationCommand")
                .and_then(|command| command.text_at(&["token"]))
        })
        .map(str::to_owned)
}

pub(crate) fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(|value| value.message(&[]))
        .map(|text| one_line(&text))
        .filter(|text| !text.is_empty())
}

pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn thumbnails(value: Option<&Value>) -> Thumbnails {
    let Some(value) = value else {
        return Thumbnails::default();
    };
    let list = value
        .get("thumbnails")
        .or_else(|| value.get("sources"))
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    let found: Vec<Thumbnail> = list
        .into_iter()
        .flatten()
        .filter_map(|thumbnail| {
            let url = thumbnail.text_at(&["url"])?;
            let url = match url.strip_prefix("//") {
                Some(rest) => format!("https://{rest}"),
                None => url.to_owned(),
            };
            Some(Thumbnail {
                url,
                width: thumbnail
                    .at(&["width"])
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32,
                height: thumbnail
                    .at(&["height"])
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32,
            })
        })
        .collect();
    Thumbnails::from(found)
}

pub(crate) fn clock(text: &str) -> Option<Duration> {
    let text = text.trim();
    if text.is_empty() || !text.contains(':') {
        return None;
    }
    text.split(':')
        .try_fold(0u64, |total, part| {
            let part = part.trim();
            (!part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
                .then(|| part.parse::<u64>().ok())
                .flatten()
                .map(|value| total * 60 + value)
        })
        .map(Duration::from_secs)
}

fn byline(value: &Value) -> Option<ChannelRef> {
    let owner = ["ownerText", "longBylineText", "shortBylineText"]
        .iter()
        .find_map(|key| value.get(*key))?;
    let name = text(Some(owner))?;
    let id = owner
        .text_at(&[
            "runs",
            "0",
            "navigationEndpoint",
            "browseEndpoint",
            "browseId",
        ])
        .filter(|id| id.starts_with("UC"))
        .map(ChannelId::new);
    let avatar = value
        .at(&[
            "channelThumbnailSupportedRenderers",
            "channelThumbnailWithLinkRenderer",
            "thumbnail",
        ])
        .or_else(|| value.get("channelThumbnail"));
    Some(ChannelRef {
        id,
        name,
        avatar: thumbnails(avatar),
        verified: verified(value.get("ownerBadges")),
    })
}

pub(crate) fn verified(badges: Option<&Value>) -> bool {
    badges.is_some_and(|badges| {
        let shown = badges.to_string();
        shown.contains("BADGE_STYLE_TYPE_VERIFIED")
            || shown.contains("CHECK_CIRCLE")
            || shown.contains("AUDIO_BADGE")
    })
}

fn badge_styles(value: &Value) -> Vec<&str> {
    value
        .list(&["badges"])
        .iter()
        .filter_map(|badge| badge.text_at(&["metadataBadgeRenderer", "style"]))
        .collect()
}

fn video_renderer(value: &Value) -> Option<Video> {
    let id = VideoId::new(value.text_at(&["videoId"])?);
    let title = text(value.get("title"))
        .or_else(|| text(value.get("headline")))
        .unwrap_or_default();
    let overlay = value.first("thumbnailOverlayTimeStatusRenderer");
    let overlay_style = overlay.and_then(|overlay| overlay.text_at(&["style"]));
    let length_text = text(value.get("lengthText"))
        .or_else(|| text(overlay.and_then(|overlay| overlay.get("text"))));
    let length = length_text.as_deref().and_then(clock).or_else(|| {
        value
            .text_at(&["lengthSeconds"])
            .and_then(|seconds| seconds.parse().ok())
            .map(Duration::from_secs)
    });
    let styles = badge_styles(value);
    let form = if value
        .at(&["navigationEndpoint", "reelWatchEndpoint"])
        .is_some()
        || overlay_style == Some("SHORTS")
    {
        Form::Short
    } else if styles.contains(&"BADGE_STYLE_TYPE_LIVE_NOW") || overlay_style == Some("LIVE") {
        Form::Live
    } else if value.get("upcomingEventData").is_some() || overlay_style == Some("UPCOMING") {
        Form::Upcoming
    } else {
        Form::Regular
    };
    let (views, published) = match value.get("videoInfo") {
        Some(info) => info_parts(info),
        None => (
            text(value.get("shortViewCountText")).or_else(|| text(value.get("viewCountText"))),
            text(value.get("publishedTimeText")),
        ),
    };
    let snippet = value
        .at(&["detailedMetadataSnippets", "0", "snippetText"])
        .or_else(|| value.get("descriptionSnippet"));
    let mut thumbnails = thumbnails(value.get("thumbnail"));
    if thumbnails.is_empty() {
        thumbnails = id.thumbnails();
    }
    let watched = value
        .first("thumbnailOverlayResumePlaybackRenderer")
        .and_then(|resume| resume.at(&["percentDurationWatched"]))
        .and_then(Value::as_f64)
        .map(|percent| percent.clamp(0.0, 100.0) as u8);
    Some(Video {
        id,
        title,
        channel: byline(value),
        thumbnails,
        length: length.filter(|_| form == Form::Regular || form == Form::Short),
        views,
        published,
        form,
        members_only: styles.contains(&"BADGE_STYLE_TYPE_MEMBERS_ONLY"),
        snippet: text(snippet),
        watched,
    })
}

fn info_parts(info: &Value) -> (Option<String>, Option<String>) {
    let parts: Vec<String> = info
        .list(&["runs"])
        .iter()
        .filter_map(|run| run.text_at(&["text"]))
        .map(str::trim)
        .filter(|part| !part.is_empty() && *part != "•")
        .map(str::to_owned)
        .collect();
    (parts.first().cloned(), parts.get(1).cloned())
}

fn reel_item(value: &Value) -> Option<Video> {
    let id = VideoId::new(value.text_at(&["videoId"])?);
    let mut video = Video::bare(id, Form::Short);
    video.title = text(value.get("headline")).unwrap_or_default();
    video.views = text(value.get("viewCountText"));
    let pictured = thumbnails(value.get("thumbnail"));
    if !pictured.is_empty() {
        video.thumbnails = pictured;
    }
    Some(video)
}

fn shorts_lockup(value: &Value) -> Option<Video> {
    let id = value
        .text_at(&["onTap", "innertubeCommand", "reelWatchEndpoint", "videoId"])
        .map(str::to_owned)
        .or_else(|| {
            value
                .text_at(&["entityId"])
                .map(|entity| entity.trim_start_matches("shorts-shelf-item-").to_owned())
        })?;
    let mut video = Video::bare(VideoId::new(id), Form::Short);
    video.title = value
        .text_at(&["overlayMetadata", "primaryText", "content"])
        .map(one_line)
        .unwrap_or_default();
    video.views = value
        .text_at(&["overlayMetadata", "secondaryText", "content"])
        .map(str::to_owned);
    let pictured = thumbnails(value.at(&["thumbnail"]));
    if !pictured.is_empty() {
        video.thumbnails = pictured;
    }
    Some(video)
}

struct Metadata<'a> {
    rows: Vec<Vec<&'a Value>>,
}

impl<'a> Metadata<'a> {
    fn new(lockup: &'a Value) -> Metadata<'a> {
        let rows = lockup
            .list(&[
                "metadata",
                "lockupMetadataViewModel",
                "metadata",
                "contentMetadataViewModel",
                "metadataRows",
            ])
            .iter()
            .map(|row| row.list(&["metadataParts"]).iter().collect())
            .collect();
        Metadata { rows }
    }

    fn content(part: &Value) -> Option<String> {
        part.text_at(&["text", "content"])
            .map(one_line)
            .filter(|text| !text.is_empty())
    }

    fn channel_part(&self) -> Option<&'a Value> {
        self.rows
            .iter()
            .flatten()
            .copied()
            .find(|part| channel_in(part).is_some())
            .or_else(|| match self.rows.len() {
                0 | 1 => None,
                _ => self.rows.first().and_then(|row| row.first()).copied(),
            })
    }

    fn facts(&self) -> Vec<String> {
        let channel = self.channel_part();
        self.rows
            .iter()
            .flatten()
            .copied()
            .filter(|part| Some(*part) != channel)
            .filter_map(Metadata::content)
            .collect()
    }
}

fn channel_in(node: &Value) -> Option<ChannelId> {
    node.every("browseEndpoint")
        .into_iter()
        .filter_map(|browse| browse.text_at(&["browseId"]))
        .find(|id| id.starts_with("UC"))
        .map(ChannelId::new)
}

fn lockup(value: &Value) -> Option<Item> {
    let id = value.text_at(&["contentId"])?;
    let kind = value.text_at(&["contentType"]).unwrap_or_default();
    let meta = value.at(&["metadata", "lockupMetadataViewModel"])?;
    let title = meta
        .text_at(&["title", "content"])
        .map(one_line)
        .unwrap_or_default();
    let image = value
        .at(&["contentImage", "thumbnailViewModel"])
        .or_else(|| {
            value.at(&[
                "contentImage",
                "collectionThumbnailViewModel",
                "primaryThumbnail",
                "thumbnailViewModel",
            ])
        });
    let pictured = thumbnails(image.and_then(|image| image.get("image")));
    let badges: Vec<&Value> = image
        .map(|image| image.every("thumbnailBadgeViewModel"))
        .unwrap_or_default();
    let metadata = Metadata::new(value);
    let channel_part = metadata.channel_part();
    let avatar = meta.at(&["image", "decoratedAvatarViewModel"]);
    let channel = channel_part
        .and_then(Metadata::content)
        .map(|name| ChannelRef {
            id: channel_part
                .and_then(channel_in)
                .or_else(|| avatar.and_then(channel_in)),
            name,
            avatar: thumbnails(
                avatar.and_then(|avatar| avatar.at(&["avatar", "avatarViewModel", "image"])),
            ),
            verified: channel_part.is_some_and(|part| verified(Some(part))),
        });
    let facts = metadata.facts();
    match kind {
        "LOCKUP_CONTENT_TYPE_VIDEO" | "LOCKUP_CONTENT_TYPE_MUSIC" | "LOCKUP_CONTENT_TYPE_SHORT" => {
            let styles: Vec<&str> = badges
                .iter()
                .filter_map(|badge| badge.text_at(&["badgeStyle"]))
                .collect();
            let form = if kind == "LOCKUP_CONTENT_TYPE_SHORT" {
                Form::Short
            } else if styles.contains(&"THUMBNAIL_OVERLAY_BADGE_STYLE_LIVE") {
                Form::Live
            } else if styles.contains(&"THUMBNAIL_OVERLAY_BADGE_STYLE_UPCOMING") {
                Form::Upcoming
            } else {
                Form::Regular
            };
            let length = badges
                .iter()
                .filter_map(|badge| badge.text_at(&["text"]))
                .find_map(clock);
            let watched = image
                .and_then(|image| image.first("thumbnailOverlayProgressBarViewModel"))
                .and_then(|bar| bar.at(&["startPercent"]))
                .and_then(Value::as_f64)
                .map(|percent| percent.clamp(0.0, 100.0) as u8);
            let video_id = VideoId::new(id);
            let thumbnails = match pictured.is_empty() {
                true => video_id.thumbnails(),
                false => pictured,
            };
            Some(Item::Video(Video {
                id: video_id,
                title,
                channel,
                thumbnails,
                length,
                views: facts.first().cloned(),
                published: facts.get(1).cloned(),
                form,
                members_only: value.to_string().contains("MEMBERS_ONLY"),
                snippet: None,
                watched,
            }))
        }
        "LOCKUP_CONTENT_TYPE_PLAYLIST"
        | "LOCKUP_CONTENT_TYPE_PODCAST"
        | "LOCKUP_CONTENT_TYPE_ALBUM"
        | "LOCKUP_CONTENT_TYPE_COURSE"
        | "LOCKUP_CONTENT_TYPE_SHOW" => Some(Item::Playlist(PlaylistCard {
            id: PlaylistId::new(id),
            title,
            thumbnails: pictured,
            channel,
            count: badges
                .iter()
                .find_map(|badge| badge.text_at(&["text"]))
                .map(str::to_owned),
            first: value
                .first("watchEndpoint")
                .and_then(|watch| watch.text_at(&["videoId"]))
                .map(VideoId::new),
        })),
        "LOCKUP_CONTENT_TYPE_CHANNEL" => Some(Item::Channel(ChannelCard {
            id: ChannelId::new(id),
            name: title,
            handle: facts.iter().find(|fact| fact.starts_with('@')).cloned(),
            avatar: pictured,
            subscribers: facts.iter().find(|fact| !fact.starts_with('@')).cloned(),
            verified: false,
        })),
        _ => None,
    }
}

fn channel_renderer(value: &Value) -> Option<ChannelCard> {
    let id = ChannelId::new(value.text_at(&["channelId"])?);
    let first = text(value.get("subscriberCountText"));
    let second = text(value.get("videoCountText"));
    let (handle, subscribers) = match first {
        Some(handle) if handle.starts_with('@') => (Some(handle), second),
        other => (None, other),
    };
    Some(ChannelCard {
        id,
        name: text(value.get("title")).unwrap_or_default(),
        handle,
        avatar: thumbnails(value.get("thumbnail")),
        subscribers,
        verified: verified(value.get("ownerBadges")),
    })
}

fn playlist_renderer(value: &Value) -> Option<PlaylistCard> {
    let id = PlaylistId::new(value.text_at(&["playlistId"])?);
    let pictured = value
        .at(&["thumbnails", "0"])
        .or_else(|| value.get("thumbnail"))
        .or_else(|| {
            value
                .get("thumbnailRenderer")
                .and_then(|t| t.first("thumbnail"))
        });
    Some(PlaylistCard {
        id,
        title: text(value.get("title")).unwrap_or_default(),
        thumbnails: thumbnails(pictured),
        channel: byline(value),
        count: text(value.get("videoCountText"))
            .or_else(|| text(value.get("videoCountShortText")))
            .or_else(|| value.text_at(&["videoCount"]).map(str::to_owned)),
        first: value
            .text_at(&["navigationEndpoint", "watchEndpoint", "videoId"])
            .map(VideoId::new),
    })
}

impl Page {
    #[must_use]
    pub fn from_response(answer: &Value, endpoint: Endpoint) -> Page {
        page(answer, endpoint)
    }
}
