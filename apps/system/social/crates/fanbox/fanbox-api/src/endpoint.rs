use serde_json::{Value, json};
use url::Url;

use crate::model::PostId;

pub const API: &str = "https://api.fanbox.cc";
const PAGE_SIZE: &str = "10";
const RECOMMENDED: &str = "20";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reading {
    MarkRead,
    KeepUnread,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Post {
    pub url: String,
    pub body: Value,
}

fn get(name: &str, query: &[(&str, &str)]) -> String {
    let mut url = Url::parse(API).expect("the FANBOX API address is valid");
    url.set_path(name);
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    url.into()
}

fn post(name: &str, body: Value) -> Post {
    Post {
        url: format!("{API}/{name}"),
        body,
    }
}

#[must_use]
pub fn home() -> String {
    get("post.listHome", &[("limit", PAGE_SIZE)])
}

#[must_use]
pub fn supporting() -> String {
    get("post.listSupporting", &[("limit", PAGE_SIZE)])
}

#[must_use]
pub fn creator_pages(creator: &str) -> String {
    get("post.paginateCreator", &[("creatorId", creator)])
}

#[must_use]
pub fn article(id: &PostId) -> String {
    get("post.info", &[("postId", &id.0)])
}

#[must_use]
pub fn comments(id: &PostId) -> String {
    get(
        "post.getComments",
        &[("postId", &id.0), ("limit", PAGE_SIZE)],
    )
}

#[must_use]
pub fn creator(creator: &str) -> String {
    get("creator.get", &[("creatorId", creator)])
}

#[must_use]
pub fn plans(creator: &str) -> String {
    get("plan.listCreator", &[("creatorId", creator)])
}

#[must_use]
pub fn supported_plans() -> String {
    get("plan.listSupporting", &[])
}

#[must_use]
pub fn followed_creators() -> String {
    get("creator.listFollowing", &[])
}

#[must_use]
pub fn recommended_creators() -> String {
    get("creator.listRecommended", &[("limit", RECOMMENDED)])
}

#[must_use]
pub fn search_creators(query: &str, page: u32) -> String {
    get(
        "creator.search",
        &[("q", query), ("page", &page.to_string())],
    )
}

#[must_use]
pub fn notices(page: u32, reading: Reading) -> String {
    let skip_marking = match reading {
        Reading::MarkRead => "0",
        Reading::KeepUnread => "1",
    };
    get(
        "bell.list",
        &[
            ("page", &page.to_string()),
            ("skipConvertUnreadNotification", skip_marking),
            ("commentOnly", "0"),
        ],
    )
}

#[must_use]
pub fn unread_notices() -> String {
    get("bell.countUnread", &[])
}

#[must_use]
pub fn like(id: &PostId) -> Post {
    post("post.likePost", json!({ "postId": id.0 }))
}

#[must_use]
pub fn follow(user: &str) -> Post {
    post("follow.create", json!({ "creatorUserId": user }))
}

#[must_use]
pub fn unfollow(user: &str) -> Post {
    post("follow.delete", json!({ "creatorUserId": user }))
}

#[must_use]
pub fn add_comment(id: &PostId, body: &str, parent: Option<(&str, &str)>) -> Post {
    let (root, parent) = parent.unwrap_or(("0", "0"));
    post(
        "post.addComment",
        json!({
            "postId": id.0,
            "rootCommentId": root,
            "parentCommentId": parent,
            "body": body,
        }),
    )
}

#[must_use]
pub fn delete_comment(comment: &str) -> Post {
    post("post.deleteComment", json!({ "commentId": comment }))
}
