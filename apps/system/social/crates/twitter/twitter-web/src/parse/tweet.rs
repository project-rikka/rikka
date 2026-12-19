use std::sync::Arc;

use serde_json::Value;
use twitter_core::{
    Context, Counts, Edits, Engagement, Post, Quoted, ReplyTo, Tweet, TweetId, UserId,
};

use crate::json::{array, at, flag, id as read_id, number, owned, text, typename};
use crate::parse::card::card;
use crate::parse::media::media;
use crate::parse::text::{
    Entity, build, entity_set, hashtags, hidden, indices, links, mentions, rich_text,
    richtext_styles,
};
use crate::parse::time::{legacy_time, stamp};
use crate::parse::user::user_result;

pub(crate) enum Resolved {
    Tweet(Post),
    Unavailable(String),
}

const UNAVAILABLE: &str = "This post is unavailable.";

pub(crate) fn tweet_results(results: &Value) -> Option<Resolved> {
    let result = at(results, &["result"]).unwrap_or(results);
    resolve(result, true)
}

pub(crate) fn post(results: &Value) -> Option<Post> {
    match tweet_results(results)? {
        Resolved::Tweet(post) => Some(post),
        Resolved::Unavailable(_) => None,
    }
}

fn resolve(result: &Value, quotes: bool) -> Option<Resolved> {
    match typename(result) {
        "TweetWithVisibilityResults" => {
            let notice = owned(result, &["tweet_interstitial", "text", "text"])
                .or_else(|| owned(result, &["soft_intervention_pivot", "text", "text"]));
            let inner = at(result, &["tweet"])?;
            let mut post = tweet(inner, quotes)?;
            if notice.is_some() {
                let mut tweet = (*post.tweet).clone();
                tweet.notice = notice;
                post.tweet = Arc::new(tweet);
            }
            Some(Resolved::Tweet(post))
        }
        "TweetTombstone" => Some(Resolved::Unavailable(
            owned(result, &["tombstone", "text", "text"]).unwrap_or_else(|| UNAVAILABLE.to_owned()),
        )),
        "TweetUnavailable" | "TweetPreviewDisplay" => Some(Resolved::Unavailable(
            owned(result, &["reason"]).map_or_else(|| UNAVAILABLE.to_owned(), unavailable_reason),
        )),
        _ => tweet(result, quotes).map(Resolved::Tweet),
    }
}

fn unavailable_reason(reason: String) -> String {
    match reason.as_str() {
        "Protected" => "This post is from an account that has protected its posts.".to_owned(),
        "Suspended" => "This post is from a suspended account.".to_owned(),
        "NsfwLoggedOut" | "Nsfw" => "This post may contain sensitive content.".to_owned(),
        _ => UNAVAILABLE.to_owned(),
    }
}

fn tweet(result: &Value, quotes: bool) -> Option<Post> {
    let legacy = at(result, &["legacy"]).unwrap_or(&Value::Null);
    let id: TweetId = read_id(result, &["rest_id"]).or_else(|| read_id(legacy, &["id_str"]))?;
    let author = at(result, &["core", "user_results"])
        .or_else(|| at(result, &["core", "user_result"]))
        .and_then(user_result)?;
    if let Some(original) = at(legacy, &["retweeted_status_results"])
        .or_else(|| at(result, &["retweeted_status_results"]))
        .and_then(tweet_results)
    {
        return match original {
            Resolved::Tweet(original) => Some(Post {
                tweet: original.tweet,
                context: Some(Context::Reposted(author)),
            }),
            Resolved::Unavailable(_) => None,
        };
    }
    let quoted_id: Option<TweetId> = read_id(result, &["quoted_tweet_results", "rest_id"])
        .or_else(|| read_id(legacy, &["quoted_status_id_str"]));
    let quoted = if quotes {
        at(result, &["quoted_tweet_results", "result"]).and_then(|quoted| {
            Some(match resolve(quoted, false)? {
                Resolved::Tweet(post) => Quoted::Tweet(post.tweet),
                Resolved::Unavailable(reason) => Quoted::Unavailable(reason),
            })
        })
    } else {
        None
    };
    let text = body(result, legacy, quoted_id);
    let created_at = at(result, &["details", "created_at_ms"])
        .and_then(stamp)
        .or_else(|| text_at(legacy, "created_at").and_then(legacy_time))
        .or_else(|| id.minted_at())
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    let count = |modern: &str, classic: &str| {
        number(result, &["counts", modern])
            .or_else(|| number(legacy, &[classic]))
            .unwrap_or(0)
    };
    let engaged = |modern: &str, classic: &str| {
        flag(result, &["perspective", modern]) || flag(legacy, &[classic])
    };
    let mut items = array(result, &["media_entities2"]);
    if items.is_empty() {
        items = array(legacy, &["extended_entities", "media"]);
    }
    let reply_tweet: Option<TweetId> = read_id(result, &["reply_to_results", "rest_id"])
        .or_else(|| read_id(legacy, &["in_reply_to_status_id_str"]));
    let reply_user: Option<UserId> = read_id(result, &["reply_to_user_results", "rest_id"])
        .or_else(|| read_id(legacy, &["in_reply_to_user_id_str"]));
    let reply_handle = owned(
        result,
        &["reply_to_user_results", "result", "core", "screen_name"],
    )
    .or_else(|| owned(legacy, &["in_reply_to_screen_name"]));
    let reply_to = (reply_tweet.is_some() || reply_user.is_some()).then(|| ReplyTo {
        tweet: reply_tweet,
        user: reply_user,
        handle: reply_handle.unwrap_or_default(),
    });
    let edit_control = at(result, &["edit_control", "edit_control_initial"])
        .or_else(|| at(result, &["edit_control"]))
        .unwrap_or(&Value::Null);
    let tweet = Tweet {
        id,
        author,
        text,
        created_at,
        lang: owned(legacy, &["lang"]),
        conversation: read_id::<TweetId>(legacy, &["conversation_id_str"]).unwrap_or(id),
        reply_to,
        counts: Counts {
            replies: count("reply_count", "reply_count"),
            reposts: count("retweet_count", "retweet_count"),
            quotes: count("quote_count", "quote_count"),
            likes: count("favorite_count", "favorite_count"),
            bookmarks: count("bookmark_count", "bookmark_count"),
            views: number(result, &["views", "count"]),
        },
        engagement: Engagement {
            liked: engaged("favorited", "favorited"),
            reposted: engaged("retweeted", "retweeted"),
            bookmarked: engaged("bookmarked", "bookmarked"),
        },
        media: media(items),
        quoted,
        card: at(result, &["card"]).and_then(card),
        note: at(result, &["birdwatch_pivot", "subtitle"])
            .map(rich_text)
            .filter(|note| !note.is_empty()),
        edits: Edits {
            history: array(edit_control, &["edit_tweet_ids"])
                .iter()
                .filter_map(|id| id.as_str()?.parse().ok())
                .map(TweetId::new)
                .collect(),
            editable_until: at(edit_control, &["editable_until_msecs"]).and_then(stamp),
            remaining: number(edit_control, &["edits_remaining"]).unwrap_or(0) as u32,
        },
        sensitive: flag(legacy, &["possibly_sensitive"]),
        place: owned(result, &["place", "full_name"])
            .or_else(|| owned(legacy, &["place", "full_name"])),
        notice: None,
    };
    Some(Post::new(Arc::new(tweet)))
}

fn text_at<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    text(value, &[key])
}

fn body(result: &Value, legacy: &Value, quoted: Option<TweetId>) -> twitter_core::Rich {
    if let Some(note) = at(result, &["note_tweet", "note_tweet_results", "result"])
        && let Some(source) = text(note, &["text"])
    {
        let set = at(note, &["entity_set"]).unwrap_or(&Value::Null);
        let styles = richtext_styles(array(note, &["richtext", "richtext_tags"]));
        return build(source, None, entity_set(set), styles);
    }
    let details = at(result, &["details"]).unwrap_or(&Value::Null);
    let source = text(details, &["full_text"])
        .or_else(|| text(legacy, &["full_text"]))
        .unwrap_or_default();
    let visible = indices(details).or_else(|| indices(legacy));
    let pick = |modern: &[&str], classic: &[&str]| {
        let items = array(result, modern);
        if items.is_empty() {
            let items = array(details, modern);
            if items.is_empty() {
                array(legacy, classic)
            } else {
                items
            }
        } else {
            items
        }
    };
    let mut entities: Vec<Entity> =
        mentions(pick(&["mention_entities"], &["entities", "user_mentions"]));
    entities.extend(hashtags(
        pick(&["hashtag_entities"], &["entities", "hashtags"]),
        false,
    ));
    entities.extend(hashtags(
        pick(&["cashtag_entities"], &["entities", "symbols"]),
        true,
    ));
    let quote_marker = quoted.map(|id| format!("/status/{id}"));
    let urls = pick(&["url_entities"], &["entities", "urls"]);
    let (quote_links, other_links): (Vec<&Value>, Vec<&Value>) = urls.iter().partition(|url| {
        quote_marker.as_ref().is_some_and(|marker| {
            text(url, &["expanded_url"]).is_some_and(|expanded| expanded.contains(marker.as_str()))
        })
    });
    entities.extend(links(other_links));
    entities.extend(hidden(quote_links));
    entities.extend(hidden(
        array(result, &["media_entities2"])
            .iter()
            .chain(array(legacy, &["entities", "media"])),
    ));
    build(source, visible, entities, Vec::new())
}
