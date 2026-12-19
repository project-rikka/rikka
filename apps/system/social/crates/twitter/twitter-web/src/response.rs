use std::sync::Arc;

use serde_json::Value;
use twitter_core::{Error, List, Page, Post, Result, TweetId, User};

use crate::json::{array, at, number, owned, typename};
use crate::parse::list::list;
use crate::parse::timeline::page;
use crate::parse::tweet::{Resolved, tweet_results};
use crate::parse::user::{user, user_result};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conversation {
    pub focal: Option<Post>,
    pub page: Page,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Typeahead {
    pub users: Vec<Arc<User>>,
    pub queries: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BadgeCounts {
    pub notifications: u64,
    pub chats: u64,
}

pub fn timeline(response: &Value) -> Page {
    page(response)
}

pub fn profile(response: &Value, handle: &str) -> Result<Arc<User>> {
    let result = at(response, &["data", "user_result_by_screen_name", "result"])
        .or_else(|| at(response, &["data", "user", "result"]))
        .ok_or_else(|| Error::Missing(format!("@{handle}")))?;
    if typename(result) == "UserUnavailable" {
        return Err(match owned(result, &["unavailable_reason"]).as_deref() {
            Some("Suspended") => Error::Denied(format!("@{handle} is suspended")),
            _ => Error::Missing(format!("@{handle}")),
        });
    }
    user(result)
        .map(Arc::new)
        .ok_or_else(|| Error::unreadable(format!("profile of @{handle}")))
}

pub fn users(response: &Value) -> Vec<Arc<User>> {
    let list = at(response, &["data", "users"])
        .or_else(|| at(response, &["data", "user_results_by_rest_ids"]))
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    list.iter().filter_map(user_result).collect()
}

pub fn conversation(response: &Value, focal: TweetId) -> Conversation {
    let page = at(
        response,
        &["data", "threaded_conversation_with_injections_v2"],
    )
    .map(page)
    .unwrap_or_default();
    let focal = page.post(focal).cloned().or_else(|| {
        at(response, &["data", "tweet_result_by_rest_id"])
            .and_then(tweet_results)
            .and_then(|resolved| match resolved {
                Resolved::Tweet(post) => Some(post),
                Resolved::Unavailable(_) => None,
            })
    });
    Conversation { focal, page }
}

pub fn single_tweet(response: &Value) -> Result<Post> {
    let results = at(response, &["data", "tweet_result_by_rest_id"])
        .or_else(|| at(response, &["data", "tweetResult"]))
        .ok_or_else(|| Error::Missing("post".to_owned()))?;
    match tweet_results(results) {
        Some(Resolved::Tweet(post)) => Ok(post),
        Some(Resolved::Unavailable(reason)) => Err(Error::Missing(reason)),
        None => Err(Error::unreadable("post")),
    }
}

pub fn created_tweet(response: &Value) -> Result<Post> {
    let results = at(response, &["data", "create_tweet", "tweet_results"])
        .or_else(|| at(response, &["data", "notetweet_create", "tweet_results"]))
        .ok_or_else(|| Error::unreadable("created post"))?;
    match tweet_results(results) {
        Some(Resolved::Tweet(post)) => Ok(post),
        _ => Err(Error::unreadable("created post")),
    }
}

pub fn typeahead(response: &Value) -> Typeahead {
    let items = array(
        response,
        &[
            "data",
            "viewer",
            "search_search_by_raw_query",
            "global_search_typeahead",
            "items",
        ],
    );
    let mut found = Typeahead::default();
    for item in items {
        match typename(item) {
            "TypeaheadUserItem" => {
                if let Some(user) = at(item, &["user_results"]).and_then(user_result) {
                    found.users.push(user);
                }
            }
            "TypeaheadQuerySuggestionItem" => {
                if let Some(query) = owned(item, &["query"]) {
                    found.queries.push(query);
                }
            }
            _ => {}
        }
    }
    found
}

pub fn badge_counts(response: &Value) -> BadgeCounts {
    let counts = at(
        response,
        &[
            "data",
            "viewer_v2",
            "user_results",
            "result",
            "badge_counts",
        ],
    )
    .unwrap_or(&Value::Null);
    BadgeCounts {
        notifications: number(counts, &["ntab_unread_count"]).unwrap_or(0),
        chats: number(counts, &["xchat_unread_count"]).unwrap_or(0),
    }
}

pub fn list_info(response: &Value) -> Result<List> {
    let found = at(response, &["data", "list_by_rest_id_v2"])
        .or_else(|| at(response, &["data", "list"]))
        .or_else(|| at(response, &["data", "list_create_v2"]))
        .or_else(|| at(response, &["data", "list_subscribe_v3"]))
        .ok_or_else(|| Error::Missing("list".to_owned()))?;
    list(found).ok_or_else(|| Error::unreadable("list"))
}
