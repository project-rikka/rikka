use std::collections::HashMap;

use rikka_innertube::Walk;
use serde_json::Value;

use crate::items::{continuation_token, text};
use crate::model::{
    ChannelId, Comment, Comments, Continuation, Endpoint, Sorting, Thread, Thumbnail, Thumbnails,
};
use crate::rich::Rich;

const HEARTED: &str = "TOOLBAR_HEART_STATE_HEARTED";

pub(crate) fn comments(answer: &Value) -> Comments {
    let entities = Entities::new(answer);
    let mut found = Comments::default();
    for key in [
        "onResponseReceivedEndpoints",
        "onResponseReceivedActions",
        "onResponseReceivedCommands",
    ] {
        if let Some(received) = answer.get(key) {
            gather(received, &entities, &mut found);
        }
    }
    found
}

fn gather(node: &Value, entities: &Entities<'_>, found: &mut Comments) {
    match node {
        Value::Object(map) => {
            for (key, value) in map {
                match key.as_str() {
                    "commentThreadRenderer" => {
                        if let Some(thread) = thread(value, entities) {
                            found.threads.push(thread);
                        }
                    }
                    "commentViewModel" => {
                        let model = value.get("commentViewModel").unwrap_or(value);
                        if let Some(comment) = entities.comment(model) {
                            found.threads.push(Thread {
                                comment,
                                replies: None,
                            });
                        }
                    }
                    "commentsHeaderRenderer" => header(value, found),
                    "continuationItemRenderer" => {
                        found.continuation = continuation_token(value).map(next);
                    }
                    _ => gather(value, entities, found),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| gather(item, entities, found)),
        _ => {}
    }
}

fn next(token: String) -> Continuation {
    Continuation {
        endpoint: Endpoint::Next,
        token,
    }
}

fn header(value: &Value, found: &mut Comments) {
    found.count =
        text(value.get("countText")).filter(|count| count.chars().any(|c| c.is_ascii_digit()));
    found.sortings = value
        .list(&["sortMenu", "sortFilterSubMenuRenderer", "subMenuItems"])
        .iter()
        .filter_map(|item| {
            Some(Sorting {
                title: item.text_at(&["title"])?.to_owned(),
                continuation: next(
                    item.text_at(&["serviceEndpoint", "continuationCommand", "token"])?
                        .to_owned(),
                ),
                selected: item
                    .at(&["selected"])
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .collect();
}

fn thread(value: &Value, entities: &Entities<'_>) -> Option<Thread> {
    let model = value.at(&["commentViewModel", "commentViewModel"])?;
    let comment = entities.comment(model)?;
    let replies = value
        .at(&["replies", "commentRepliesRenderer"])
        .and_then(|replies| replies.first("continuationItemRenderer"))
        .and_then(continuation_token)
        .map(next);
    Some(Thread { comment, replies })
}

struct Entities<'a> {
    payloads: HashMap<&'a str, &'a Value>,
}

impl<'a> Entities<'a> {
    fn new(answer: &'a Value) -> Entities<'a> {
        let payloads = answer
            .list(&["frameworkUpdates", "entityBatchUpdate", "mutations"])
            .iter()
            .filter_map(|mutation| {
                let key = mutation.text_at(&["entityKey"])?;
                let payload = mutation.get("payload")?.as_object()?.values().next()?;
                Some((key, payload))
            })
            .collect();
        Entities { payloads }
    }

    fn comment(&self, model: &Value) -> Option<Comment> {
        let payload = self.payloads.get(model.text_at(&["commentKey"])?)?;
        let properties = payload.get("properties")?;
        let author = payload.get("author")?;
        let toolbar = payload.get("toolbar");
        let hearted = model
            .text_at(&["toolbarStateKey"])
            .and_then(|key| self.payloads.get(key))
            .and_then(|state| state.text_at(&["heartState"]))
            == Some(HEARTED);
        let avatar = author
            .text_at(&["avatarThumbnailUrl"])
            .map(|url| {
                Thumbnails::from(vec![Thumbnail {
                    url: url.to_owned(),
                    width: 88,
                    height: 88,
                }])
            })
            .unwrap_or_default();
        let count = |key: &str| {
            toolbar
                .and_then(|toolbar| toolbar.text_at(&[key]))
                .map(str::trim)
                .filter(|count| !count.is_empty() && *count != "0")
                .map(str::to_owned)
        };
        Some(Comment {
            id: properties.text_at(&["commentId"])?.to_owned(),
            author: author
                .text_at(&["displayName"])
                .unwrap_or_default()
                .to_owned(),
            author_channel: author.text_at(&["channelId"]).map(ChannelId::new),
            avatar,
            text: properties
                .get("content")
                .and_then(Rich::from_attributed)
                .unwrap_or_default(),
            published: properties
                .text_at(&["publishedTime"])
                .unwrap_or_default()
                .to_owned(),
            likes: count("likeCountNotliked"),
            replies: count("replyCount"),
            hearted,
            pinned: model.get("pinnedText").is_some(),
            creator: author
                .at(&["isCreator"])
                .and_then(Value::as_bool)
                .unwrap_or(false),
            verified: author
                .at(&["isVerified"])
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
    }
}

impl Comments {
    #[must_use]
    pub fn from_response(answer: &Value) -> Comments {
        comments(answer)
    }
}
