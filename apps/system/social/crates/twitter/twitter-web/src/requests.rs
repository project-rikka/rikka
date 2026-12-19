use serde_json::{Value, json};
use twitter_core::{Cursor, ListId, MediaId, NotificationTab, ReplyAudience, TweetId, UserId};

use crate::operation::{self, GraphqlRequest, Operation};

pub const PAGE_SIZE: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feed {
    ForYou,
    Following,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfileTab {
    Posts,
    Replies,
    Photos,
    Videos,
    Likes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchTab {
    Top,
    Latest,
    People,
    Media,
    Lists,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum People {
    Followers,
    Following,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Engagers {
    Likes,
    Reposts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ranking {
    Relevance,
    Recency,
    Likes,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Composition {
    pub text: String,
    pub reply_to: Option<TweetId>,
    pub attachment_url: Option<String>,
    pub media: Vec<MediaId>,
    pub sensitive: bool,
    pub card_uri: Option<String>,
    pub audience: ReplyAudience,
    pub long: bool,
}

impl ProfileTab {
    pub const ALL: [ProfileTab; 5] = [
        ProfileTab::Posts,
        ProfileTab::Replies,
        ProfileTab::Photos,
        ProfileTab::Videos,
        ProfileTab::Likes,
    ];
}

impl SearchTab {
    pub const ALL: [SearchTab; 5] = [
        SearchTab::Top,
        SearchTab::Latest,
        SearchTab::People,
        SearchTab::Media,
        SearchTab::Lists,
    ];

    #[must_use]
    pub fn product(self) -> &'static str {
        match self {
            SearchTab::Top => "Top",
            SearchTab::Latest => "Latest",
            SearchTab::People => "People",
            SearchTab::Media => "Media",
            SearchTab::Lists => "Lists",
        }
    }
}

fn cursor_value(cursor: Option<&Cursor>) -> Value {
    cursor.map_or(Value::Null, |cursor| Value::String(cursor.0.clone()))
}

fn timeline(operation: Operation, mut variables: Value, cursor: Option<&Cursor>) -> GraphqlRequest {
    if let Value::Object(map) = &mut variables {
        map.insert("count".to_owned(), json!(PAGE_SIZE));
        map.insert("cursor".to_owned(), cursor_value(cursor));
    }
    GraphqlRequest::new(operation, variables)
}

#[must_use]
pub fn home(feed: Feed, cursor: Option<&Cursor>, seen: &[TweetId]) -> GraphqlRequest {
    let seen: Vec<String> = seen.iter().map(ToString::to_string).collect();
    match feed {
        Feed::ForYou => timeline(
            operation::HOME_TIMELINE,
            json!({ "requestContext": cursor.map_or("launch", |_| "ptr"), "seenTweetIds": seen }),
            cursor,
        ),
        Feed::Following => timeline(
            operation::HOME_LATEST_TIMELINE,
            json!({ "enableRanking": false, "requestContext": cursor.map_or("launch", |_| "ptr"), "seenTweetIds": seen }),
            cursor,
        ),
    }
}

#[must_use]
pub fn conversation(focal: TweetId, cursor: Option<&Cursor>, ranking: Ranking) -> GraphqlRequest {
    let ranking = match ranking {
        Ranking::Relevance => "Relevance",
        Ranking::Recency => "Recency",
        Ranking::Likes => "Likes",
    };
    GraphqlRequest::new(
        operation::TWEET_DETAIL,
        json!({
            "focalTweetId": focal.to_string(),
            "cursor": cursor_value(cursor),
            "referrer": "tweet",
            "rankingMode": ranking,
            "withFocalTweet": true,
        }),
    )
}

#[must_use]
pub fn tweet(id: TweetId) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::TWEET_RESULT,
        json!({ "restId": id.to_string(), "withFocalTweet": true }),
    )
}

#[must_use]
pub fn profile(handle: &str) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::USER_BY_SCREEN_NAME,
        json!({ "screenName": handle, "withIdentity": true }),
    )
}

#[must_use]
pub fn users(ids: &[UserId]) -> GraphqlRequest {
    let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
    GraphqlRequest::new(operation::USERS_BY_REST_IDS, json!({ "userIds": ids }))
}

#[must_use]
pub fn profile_timeline(
    tab: ProfileTab,
    handle: &str,
    user: UserId,
    cursor: Option<&Cursor>,
) -> GraphqlRequest {
    match tab {
        ProfileTab::Posts => timeline(
            operation::USER_TWEETS,
            json!({ "screenName": handle, "sortByMostLiked": false }),
            cursor,
        ),
        ProfileTab::Replies => timeline(
            operation::USER_REPLIES,
            json!({ "screenName": handle }),
            cursor,
        ),
        ProfileTab::Photos => timeline(
            operation::USER_PHOTOS,
            json!({ "screenName": handle }),
            cursor,
        ),
        ProfileTab::Videos => timeline(
            operation::USER_VIDEOS,
            json!({ "screenName": handle }),
            cursor,
        ),
        ProfileTab::Likes => timeline(
            operation::LIKES,
            json!({ "userId": user.to_string() }),
            cursor,
        ),
    }
}

#[must_use]
pub fn people(kind: People, handle: &str, cursor: Option<&Cursor>) -> GraphqlRequest {
    let operation = match kind {
        People::Followers => operation::FOLLOWERS,
        People::Following => operation::FOLLOWING,
    };
    timeline(operation, json!({ "screenName": handle }), cursor)
}

#[must_use]
pub fn engagers(kind: Engagers, tweet: TweetId, cursor: Option<&Cursor>) -> GraphqlRequest {
    let operation = match kind {
        Engagers::Likes => operation::FAVORITERS,
        Engagers::Reposts => operation::RETWEETERS,
    };
    timeline(
        operation,
        json!({ "tweetId": tweet.to_string(), "enableRanking": false }),
        cursor,
    )
}

#[must_use]
pub fn search(query: &str, tab: SearchTab, cursor: Option<&Cursor>) -> GraphqlRequest {
    timeline(
        operation::SEARCH,
        json!({
            "rawQuery": query,
            "product": tab.product(),
            "querySource": "typed_query",
            "withMediaGridTweet": tab == SearchTab::Media,
        }),
        cursor,
    )
}

#[must_use]
pub fn trends(cursor: Option<&Cursor>) -> GraphqlRequest {
    timeline(operation::EXPLORE_TRENDS, json!({}), cursor)
}

#[must_use]
pub fn explore(cursor: Option<&Cursor>) -> GraphqlRequest {
    timeline(operation::EXPLORE_FOR_YOU, json!({}), cursor)
}

#[must_use]
pub fn generic_timeline(id: &str, cursor: Option<&Cursor>) -> GraphqlRequest {
    timeline(
        operation::GENERIC_TIMELINE,
        json!({ "timelineId": id }),
        cursor,
    )
}

#[must_use]
pub fn notifications(tab: NotificationTab, cursor: Option<&Cursor>) -> GraphqlRequest {
    timeline(
        operation::NOTIFICATIONS,
        json!({ "timelineType": tab.timeline_type() }),
        cursor,
    )
}

#[must_use]
pub fn notifications_seen(tab: NotificationTab, cursor: &Cursor) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::NOTIFICATIONS_SEEN,
        json!({ "cursor": cursor.0, "timelineType": tab.timeline_type() }),
    )
}

#[must_use]
pub fn bookmarks(cursor: Option<&Cursor>) -> GraphqlRequest {
    timeline(operation::BOOKMARKS, json!({}), cursor)
}

#[must_use]
pub fn list_timeline(list: ListId, cursor: Option<&Cursor>) -> GraphqlRequest {
    timeline(
        operation::LIST_TIMELINE,
        json!({ "listId": list.to_string() }),
        cursor,
    )
}

#[must_use]
pub fn list_members(list: ListId, cursor: Option<&Cursor>) -> GraphqlRequest {
    timeline(
        operation::LIST_MEMBERS,
        json!({ "listId": list.to_string() }),
        cursor,
    )
}

#[must_use]
pub fn own_lists(cursor: Option<&Cursor>) -> GraphqlRequest {
    timeline(operation::LISTS_MANAGEMENT, json!({}), cursor)
}

#[must_use]
pub fn user_lists(handle: &str, cursor: Option<&Cursor>) -> GraphqlRequest {
    timeline(
        operation::USER_LISTS,
        json!({ "screenName": handle }),
        cursor,
    )
}

#[must_use]
pub fn list(list: ListId) -> GraphqlRequest {
    GraphqlRequest::new(operation::LIST_BY_ID, json!({ "listId": list.to_string() }))
}

#[must_use]
pub fn create_list(name: &str, description: &str, private: bool) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::LIST_CREATE,
        json!({ "name": name, "description": description, "isPrivate": private }),
    )
}

#[must_use]
pub fn list_membership(list: ListId, user: UserId, member: bool) -> GraphqlRequest {
    let operation = if member {
        operation::LIST_MEMBER_ADD
    } else {
        operation::LIST_MEMBER_REMOVE
    };
    GraphqlRequest::new(
        operation,
        json!({ "listId": list.to_string(), "userId": user.to_string() }),
    )
}

#[must_use]
pub fn list_subscription(list: ListId, subscribed: bool) -> GraphqlRequest {
    let operation = if subscribed {
        operation::LIST_SUBSCRIBE
    } else {
        operation::LIST_UNSUBSCRIBE
    };
    GraphqlRequest::new(operation, json!({ "listId": list.to_string() }))
}

#[must_use]
pub fn typeahead(query: &str) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::TYPEAHEAD,
        json!({ "query": query, "cashtagQuery": query.trim_start_matches('$'), "withCashtag": query.starts_with('$') }),
    )
}

#[must_use]
pub fn badge_counts() -> GraphqlRequest {
    GraphqlRequest::new(operation::BADGE_COUNTS, json!({}))
}

#[must_use]
pub fn like(tweet: TweetId, liked: bool) -> GraphqlRequest {
    let operation = if liked {
        operation::FAVORITE
    } else {
        operation::UNFAVORITE
    };
    GraphqlRequest::new(operation, json!({ "tweetId": tweet.to_string() }))
}

#[must_use]
pub fn repost(tweet: TweetId, reposted: bool) -> GraphqlRequest {
    let operation = if reposted {
        operation::RETWEET
    } else {
        operation::UNRETWEET
    };
    GraphqlRequest::new(operation, json!({ "tweetId": tweet.to_string() }))
}

#[must_use]
pub fn bookmark(tweet: TweetId, bookmarked: bool) -> GraphqlRequest {
    let operation = if bookmarked {
        operation::BOOKMARK_ADD
    } else {
        operation::BOOKMARK_DELETE
    };
    GraphqlRequest::new(operation, json!({ "tweetId": tweet.to_string() }))
}

#[must_use]
pub fn delete(tweet: TweetId) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::DELETE_TWEET,
        json!({ "tweet_id": tweet.to_string(), "dark_request": false }),
    )
}

#[must_use]
pub fn compose(composition: &Composition) -> GraphqlRequest {
    let media = (!composition.media.is_empty()).then(|| {
        json!({
            "media_entities": composition
                .media
                .iter()
                .map(|id| json!({ "media_id": id.to_string(), "tagged_users": [] }))
                .collect::<Vec<_>>(),
            "possibly_sensitive": composition.sensitive,
        })
    });
    let reply = composition.reply_to.map(
        |tweet| json!({ "in_reply_to_tweet_id": tweet.to_string(), "exclude_reply_user_ids": [] }),
    );
    let conversation_control = composition
        .audience
        .policy()
        .map(|policy| json!({ "mode": policy }));
    let operation = if composition.long {
        operation::CREATE_NOTE_TWEET
    } else {
        operation::CREATE_TWEET
    };
    GraphqlRequest::new(
        operation,
        json!({
            "tweet_text": composition.text,
            "media": media.unwrap_or_else(|| json!({ "media_entities": [], "possibly_sensitive": false })),
            "reply": reply,
            "attachment_url": composition.attachment_url,
            "card_uri": composition.card_uri,
            "conversation_control": conversation_control,
            "semantic_annotation_ids": [],
            "isEdit": false,
        }),
    )
}
