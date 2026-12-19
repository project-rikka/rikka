use std::collections::HashSet;

use rikka_innertube::{PageId, Walk};
use serde_json::Value;

use crate::items::{self, one_line, text, thumbnails};
use crate::model::{
    Account, ChannelId, ChannelRef, Endpoint, FilterGroup, FilterOption, OwnedChannel, PlaylistId,
    PlaylistPage, Results, Roster, ShortsSequence, Subscription, VideoId,
};
use crate::rich::{Rich, Target};

const SELECTED_FILTER: &str = "FILTER_STATUS_SELECTED";
const FRESH_ENTRY: &str = "GUIDE_ENTRY_PRESENTATION_STYLE_NEW_CONTENT";
const DATASYNC_SEPARATOR: &str = "||";

pub(crate) fn playlist(answer: &Value, id: &PlaylistId) -> PlaylistPage {
    let videos = answer
        .at(&["contents"])
        .map(|contents| items::page(contents, Endpoint::Browse))
        .unwrap_or_default();
    if let Some(view) = answer.at(&[
        "header",
        "pageHeaderRenderer",
        "content",
        "pageHeaderViewModel",
    ]) {
        let mut owner = None;
        let mut details = Vec::new();
        for row in view.list(&["metadata", "contentMetadataViewModel", "metadataRows"]) {
            for part in row.list(&["metadataParts"]) {
                let attributed = part
                    .at(&["avatarStack", "avatarStackViewModel", "text"])
                    .or_else(|| part.get("text"));
                let Some(rich) = attributed.and_then(Rich::from_attributed) else {
                    continue;
                };
                let channel = rich.links.iter().find_map(|link| match &link.target {
                    Target::Channel(channel) => {
                        Some((channel.clone(), rich.text[link.range.clone()].to_owned()))
                    }
                    _ => None,
                });
                match channel {
                    Some((channel, name)) if owner.is_none() => {
                        owner = Some(ChannelRef {
                            id: Some(channel),
                            name: one_line(&name),
                            avatar: thumbnails(part.at(&[
                                "avatarStack",
                                "avatarStackViewModel",
                                "avatars",
                                "0",
                                "avatarViewModel",
                                "image",
                            ])),
                            verified: false,
                        });
                    }
                    _ => {
                        let detail = one_line(&rich.text);
                        if !detail.is_empty() {
                            details.push(detail);
                        }
                    }
                }
            }
        }
        return PlaylistPage {
            id: id.clone(),
            title: view
                .text_at(&["title", "dynamicTextViewModel", "text", "content"])
                .map(one_line)
                .unwrap_or_default(),
            owner,
            details,
            description: view
                .text_at(&[
                    "description",
                    "descriptionPreviewViewModel",
                    "description",
                    "content",
                ])
                .map(|description| description.trim().to_owned())
                .filter(|description| !description.is_empty()),
            thumbnails: thumbnails(view.at(&[
                "heroImage",
                "contentPreviewImageViewModel",
                "image",
            ])),
            videos,
        };
    }
    let old = answer.at(&["header", "playlistHeaderRenderer"]);
    PlaylistPage {
        id: id.clone(),
        title: old
            .and_then(|old| text(old.get("title")))
            .unwrap_or_default(),
        owner: old.and_then(|old| {
            let owner = old.get("ownerText")?;
            Some(ChannelRef {
                id: owner
                    .text_at(&[
                        "runs",
                        "0",
                        "navigationEndpoint",
                        "browseEndpoint",
                        "browseId",
                    ])
                    .map(ChannelId::new),
                name: text(Some(owner))?,
                avatar: Default::default(),
                verified: false,
            })
        }),
        details: [
            old.and_then(|old| text(old.get("numVideosText"))),
            old.and_then(|old| text(old.get("viewCountText"))),
        ]
        .into_iter()
        .flatten()
        .collect(),
        description: old.and_then(|old| text(old.get("descriptionText"))),
        thumbnails: thumbnails(old.and_then(|old| old.first("thumbnail"))),
        videos,
    }
}

pub(crate) fn results(answer: &Value) -> Results {
    let page = items::page(answer, Endpoint::Search);
    let filters = answer
        .first("searchFilterOptionsDialogRenderer")
        .map(|dialog| {
            dialog
                .list(&["groups"])
                .iter()
                .filter_map(|group| group.get("searchFilterGroupRenderer"))
                .map(|group| FilterGroup {
                    title: text(group.get("title")).unwrap_or_default(),
                    options: group
                        .list(&["filters"])
                        .iter()
                        .filter_map(|filter| filter.get("searchFilterRenderer"))
                        .map(|filter| FilterOption {
                            label: text(filter.get("label")).unwrap_or_default(),
                            params: filter
                                .text_at(&["navigationEndpoint", "searchEndpoint", "params"])
                                .map(str::to_owned),
                            selected: filter.text_at(&["status"]) == Some(SELECTED_FILTER),
                        })
                        .collect(),
                })
                .filter(|group| !group.options.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let corrected = answer
        .first("showingResultsForRenderer")
        .and_then(|showing| text(showing.get("correctedQuery")))
        .or_else(|| {
            answer
                .first("didYouMeanRenderer")
                .and_then(|meant| text(meant.get("correctedQuery")))
        });
    Results {
        page,
        filters,
        corrected,
    }
}

pub(crate) fn sequence(answer: &Value) -> ShortsSequence {
    let mut videos: Vec<VideoId> = Vec::new();
    for entry in answer.list(&["entries"]) {
        if let Some(id) = entry.text_at(&["command", "reelWatchEndpoint", "videoId"])
            && !videos.iter().any(|known| known.as_str() == id)
        {
            videos.push(VideoId::new(id));
        }
    }
    ShortsSequence {
        videos,
        continuation: answer
            .text_at(&["continuationEndpoint", "continuationCommand", "token"])
            .map(str::to_owned),
    }
}

pub(crate) fn seed(answer: &Value) -> ShortsSequence {
    ShortsSequence {
        videos: answer
            .text_at(&["replacementEndpoint", "reelWatchEndpoint", "videoId"])
            .filter(|id| !id.is_empty())
            .map(VideoId::new)
            .into_iter()
            .collect(),
        continuation: answer.text_at(&["sequenceContinuation"]).map(str::to_owned),
    }
}

pub(crate) fn account(answer: &Value) -> Option<Account> {
    let header = answer.first("activeAccountHeaderRenderer")?;
    Some(Account {
        name: text(header.get("accountName"))?,
        handle: text(header.get("channelHandle")),
        avatar: thumbnails(header.get("accountPhoto")),
    })
}

pub(crate) fn roster(answer: &Value) -> Roster {
    let section = answer.first("accountSectionListRenderer").unwrap_or(answer);
    let mut owner_seen = false;
    let channels = section
        .every("accountItem")
        .into_iter()
        .filter(|item| item.get("isDisabled").and_then(Value::as_bool) != Some(true))
        .filter_map(owned_channel)
        .filter(|channel| match channel.page {
            Some(_) => true,
            None => !std::mem::replace(&mut owner_seen, true),
        })
        .collect();
    Roster { channels }
}

fn owned_channel(item: &Value) -> Option<OwnedChannel> {
    let tokens = item.list(&[
        "serviceEndpoint",
        "selectActiveIdentityEndpoint",
        "supportedTokens",
    ]);
    let page = tokens
        .iter()
        .find_map(|token| token.text_at(&["pageIdToken", "pageId"]))
        .filter(|page| !page.is_empty())
        .or_else(|| {
            tokens
                .iter()
                .find_map(|token| token.text_at(&["datasyncIdToken", "datasyncIdToken"]))
                .and_then(|datasync| datasync.split_once(DATASYNC_SEPARATOR))
                .filter(|(page, account)| !page.is_empty() && !account.is_empty())
                .map(|(page, _)| page)
        })
        .map(PageId::new);
    Some(OwnedChannel {
        name: text(item.get("accountName"))?,
        handle: text(item.get("channelHandle")),
        byline: text(item.get("accountByline")),
        avatar: thumbnails(item.get("accountPhoto")),
        page,
    })
}

impl Roster {
    #[must_use]
    pub fn from_response(answer: &Value) -> Roster {
        roster(answer)
    }
}

pub(crate) fn subscriptions(answer: &Value) -> Vec<Subscription> {
    let Some(section) = answer.first("guideSubscriptionsSectionRenderer") else {
        return Vec::new();
    };
    let mut listed = HashSet::new();
    section
        .every("guideEntryRenderer")
        .into_iter()
        .filter_map(|entry| {
            let id = entry
                .text_at(&["navigationEndpoint", "browseEndpoint", "browseId"])
                .filter(|id| id.starts_with("UC"))?;
            Some(Subscription {
                channel: ChannelRef {
                    id: Some(ChannelId::new(id)),
                    name: text(entry.get("formattedTitle"))?,
                    avatar: thumbnails(entry.get("thumbnail")),
                    verified: false,
                },
                fresh: entry.text_at(&["presentationStyle"]) == Some(FRESH_ENTRY),
            })
        })
        .filter(|subscription| listed.insert(subscription.channel.id.clone()))
        .collect()
}

impl PlaylistPage {
    #[must_use]
    pub fn from_response(answer: &Value, id: &PlaylistId) -> PlaylistPage {
        playlist(answer, id)
    }
}

impl Results {
    #[must_use]
    pub fn from_response(answer: &Value) -> Results {
        results(answer)
    }
}

impl ShortsSequence {
    #[must_use]
    pub fn from_response(answer: &Value) -> ShortsSequence {
        sequence(answer)
    }
}
