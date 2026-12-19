use rikka_innertube::Walk;
use serde_json::Value;

use crate::items::{self, one_line, text, thumbnails};
use crate::model::{ChannelHeader, ChannelId, ChannelPage, ChannelTab, Endpoint, TabKind};

const TAB_KINDS: &[(&str, TabKind)] = &[
    ("EghmZWF0dXJlZ", TabKind::Home),
    ("EgZ2aWRlb3", TabKind::Videos),
    ("EgZzaG9ydH", TabKind::Shorts),
    ("EgdzdHJlYW1z", TabKind::Live),
    ("EghyZWxlYXNlc", TabKind::Releases),
    ("EglwbGF5bGlzdH", TabKind::Playlists),
    ("EgVwb3N0c", TabKind::Posts),
    ("Egljb21tdW5pdH", TabKind::Posts),
];

pub(crate) fn channel(answer: &Value, id: &ChannelId) -> ChannelPage {
    let tabs: Vec<ChannelTab> = answer
        .list(&["contents", "twoColumnBrowseResultsRenderer", "tabs"])
        .iter()
        .filter_map(|tab| tab.get("tabRenderer"))
        .filter_map(|tab| {
            let params = tab.text_at(&["endpoint", "browseEndpoint", "params"])?;
            Some(ChannelTab {
                kind: TAB_KINDS
                    .iter()
                    .find(|(prefix, _)| params.starts_with(prefix))
                    .map_or(TabKind::Other, |(_, kind)| *kind),
                title: tab.text_at(&["title"])?.to_owned(),
                params: params.to_owned(),
                selected: tab
                    .at(&["selected"])
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .filter(|tab| tab.kind != TabKind::Other)
        .collect();
    let content = answer
        .list(&["contents", "twoColumnBrowseResultsRenderer", "tabs"])
        .iter()
        .filter_map(|tab| tab.get("tabRenderer"))
        .find(|tab| tab.at(&["selected"]).and_then(Value::as_bool) == Some(true))
        .and_then(|tab| tab.get("content"))
        .map(|content| items::page(content, Endpoint::Browse))
        .unwrap_or_default();
    ChannelPage {
        header: header(answer, id),
        tabs,
        content,
    }
}

fn header(answer: &Value, id: &ChannelId) -> ChannelHeader {
    let metadata = answer.at(&["metadata", "channelMetadataRenderer"]);
    let subscribed = answer
        .first("subscriptionStateEntity")
        .or_else(|| answer.first("subscribeButtonRenderer"))
        .and_then(|state| state.at(&["subscribed"]))
        .and_then(Value::as_bool);
    if let Some(view) = answer.at(&[
        "header",
        "pageHeaderRenderer",
        "content",
        "pageHeaderViewModel",
    ]) {
        let rows: Vec<Vec<String>> = view
            .list(&["metadata", "contentMetadataViewModel", "metadataRows"])
            .iter()
            .map(|row| {
                row.list(&["metadataParts"])
                    .iter()
                    .filter_map(|part| part.text_at(&["text", "content"]))
                    .map(one_line)
                    .collect()
            })
            .collect();
        let facts: Vec<&String> = rows.iter().flatten().collect();
        let handle = facts
            .iter()
            .find(|fact| fact.starts_with('@'))
            .map(|fact| (*fact).clone());
        let others: Vec<&String> = facts
            .into_iter()
            .filter(|fact| !fact.starts_with('@'))
            .collect();
        let title = view.at(&["title", "dynamicTextViewModel", "text"]);
        return ChannelHeader {
            id: id.clone(),
            name: title
                .and_then(|title| title.text_at(&["content"]))
                .map(one_line)
                .or_else(|| {
                    metadata
                        .and_then(|metadata| metadata.text_at(&["title"]))
                        .map(str::to_owned)
                })
                .unwrap_or_default(),
            handle,
            avatar: thumbnails(view.at(&[
                "image",
                "decoratedAvatarViewModel",
                "avatar",
                "avatarViewModel",
                "image",
            ])),
            banner: thumbnails(view.at(&["banner", "imageBannerViewModel", "image"])),
            subscribers: others.first().map(|fact| (*fact).clone()),
            videos: others.get(1).map(|fact| (*fact).clone()),
            description: view
                .text_at(&[
                    "description",
                    "descriptionPreviewViewModel",
                    "description",
                    "content",
                ])
                .or_else(|| metadata.and_then(|metadata| metadata.text_at(&["description"])))
                .map(|description| description.trim().to_owned())
                .filter(|description| !description.is_empty()),
            subscribed,
            verified: title.is_some_and(|title| {
                let shown = title.to_string();
                shown.contains("CHECK_CIRCLE") || shown.contains("AUDIO_BADGE")
            }),
        };
    }
    let old = answer.at(&["header", "c4TabbedHeaderRenderer"]);
    ChannelHeader {
        id: id.clone(),
        name: old
            .and_then(|old| text(old.get("title")))
            .or_else(|| {
                metadata
                    .and_then(|metadata| metadata.text_at(&["title"]))
                    .map(str::to_owned)
            })
            .unwrap_or_default(),
        handle: old.and_then(|old| text(old.get("channelHandleText"))),
        avatar: thumbnails(
            old.and_then(|old| old.get("avatar"))
                .or_else(|| metadata.and_then(|metadata| metadata.get("avatar"))),
        ),
        banner: thumbnails(old.and_then(|old| old.get("banner"))),
        subscribers: old.and_then(|old| text(old.get("subscriberCountText"))),
        videos: old.and_then(|old| text(old.get("videosCountText"))),
        description: metadata
            .and_then(|metadata| metadata.text_at(&["description"]))
            .map(|description| description.trim().to_owned())
            .filter(|description| !description.is_empty()),
        subscribed,
        verified: old.is_some_and(|old| items::verified(old.get("badges"))),
    }
}

impl ChannelPage {
    #[must_use]
    pub fn from_response(answer: &Value, id: &ChannelId) -> ChannelPage {
        channel(answer, id)
    }
}
