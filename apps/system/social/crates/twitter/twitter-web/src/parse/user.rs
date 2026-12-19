use std::sync::Arc;

use serde_json::Value;
use twitter_core::{
    Affiliation, Avatar, Relationship, Rich, TweetId, User, UserCounts, UserId, Verification,
    Website,
};

use crate::json::{array, at, flag, id as read_id, number, owned, text, typename};
use crate::parse::text::unescape;
use crate::parse::time::{legacy_time, stamp};

pub(crate) fn user_result(results: &Value) -> Option<Arc<User>> {
    let result = at(results, &["result"]).unwrap_or(results);
    user(result).map(Arc::new)
}

pub(crate) fn user(result: &Value) -> Option<User> {
    if matches!(typename(result), "UserUnavailable") {
        return None;
    }
    let legacy = at(result, &["legacy"]);
    let field = |modern: &[&str], classic: &str| {
        owned(result, modern).or_else(|| legacy.and_then(|legacy| owned(legacy, &[classic])))
    };
    let count = |modern: &[&str], classic: &str| {
        number(result, modern).or_else(|| legacy.and_then(|legacy| number(legacy, &[classic])))
    };
    let bit = |modern: &[&str], classic: &str| {
        flag(result, modern) || legacy.is_some_and(|legacy| flag(legacy, &[classic]))
    };
    let id: UserId = read_id(result, &["rest_id"])
        .or_else(|| legacy.and_then(|legacy| read_id(legacy, &["id_str"])))?;
    let handle = field(&["core", "screen_name"], "screen_name")?;
    let name = field(&["core", "name"], "name").unwrap_or_else(|| handle.clone());
    let mut user = User::new(id, handle, name);
    user.avatar = field(&["avatar", "image_url"], "profile_image_url_https").map(Avatar::new);
    user.banner = field(&["banner", "image_url"], "profile_banner_url");
    user.bio = Rich::plain(unescape(
        &field(&["profile_bio", "description"], "description").unwrap_or_default(),
    ));
    user.location = field(&["location", "location"], "location").unwrap_or_default();
    user.website = website(result).or_else(|| legacy.and_then(classic_website));
    user.joined_at = at(result, &["core", "created_at_ms"])
        .and_then(stamp)
        .or_else(|| {
            legacy
                .and_then(|legacy| text(legacy, &["created_at"]))
                .and_then(legacy_time)
        });
    user.counts = UserCounts {
        followers: count(&["relationship_counts", "followers"], "followers_count"),
        following: count(&["relationship_counts", "following"], "friends_count"),
        posts: count(&["tweet_counts", "tweets"], "statuses_count"),
        media: count(&["tweet_counts", "media_tweets"], "media_count"),
    };
    user.verification = verification(result);
    user.affiliation = affiliation(result);
    user.protected = bit(&["privacy", "protected"], "protected");
    user.square = text(result, &["profile_image_shape"]) == Some("Square");
    user.can_dm = bit(&["dm_permissions", "can_dm"], "can_dm");
    user.relationship = Relationship {
        following: flag(result, &["relationship_perspectives", "following"])
            || flag(result, &["is_following"])
            || legacy.is_some_and(|legacy| flag(legacy, &["following"])),
        followed_by: flag(result, &["relationship_perspectives", "followed_by"])
            || flag(result, &["is_followed_by"])
            || legacy.is_some_and(|legacy| flag(legacy, &["followed_by"])),
        follow_requested: bit(&["follow_request_sent"], "follow_request_sent"),
        blocking: bit(&["relationship_perspectives", "blocking"], "blocking"),
        blocked_by: bit(&["relationship_perspectives", "blocked_by"], "blocked_by"),
        muting: bit(&["relationship_perspectives", "muting"], "muting"),
    };
    user.pinned = array(result, &["pinned_items", "tweet_ids_str"])
        .iter()
        .chain(legacy.map_or(&[][..], |legacy| array(legacy, &["pinned_tweet_ids_str"])))
        .filter_map(|id| id.as_str()?.parse().ok())
        .map(TweetId::new)
        .collect();
    user.pinned.dedup();
    Some(user)
}

fn verification(result: &Value) -> Verification {
    let kind = text(result, &["verification", "verified_type"])
        .or_else(|| text(result, &["legacy", "verified_type"]));
    match kind {
        Some("Business") => Verification::Business,
        Some("Government") => Verification::Government,
        _ if flag(result, &["verification", "is_blue_verified"])
            || flag(result, &["is_blue_verified"]) =>
        {
            Verification::Blue
        }
        _ => Verification::None,
    }
}

fn affiliation(result: &Value) -> Option<Affiliation> {
    let label = at(
        result,
        &["identity_profile_labels_highlighted_label", "label"],
    )
    .or_else(|| at(result, &["affiliates_highlighted_label", "label"]))?;
    Some(Affiliation {
        label: owned(label, &["description"])?,
        badge: owned(label, &["badge", "url"]),
    })
}

fn website(result: &Value) -> Option<Website> {
    let url = array(result, &["profile_bio", "entities", "url", "urls"]).first()?;
    Some(Website {
        url: owned(url, &["expanded_url"]).or_else(|| owned(url, &["url"]))?,
        display: owned(url, &["display_url"]).or_else(|| owned(url, &["expanded_url"]))?,
    })
}

fn classic_website(legacy: &Value) -> Option<Website> {
    let url = array(legacy, &["entities", "url", "urls"]).first()?;
    Some(Website {
        url: owned(url, &["expanded_url"])?,
        display: owned(url, &["display_url"])?,
    })
}
