use serde_json::json;
use twitter_core::{Entry, Error, Mark, NotificationKind, TweetId, UserId, Verification};
use twitter_web::responses::{
    badge_counts, conversation, profile, single_tweet, timeline, typeahead, users,
};

fn user(id: u64, handle: &str) -> serde_json::Value {
    json!({ "__typename": "User", "rest_id": id.to_string(), "core": { "screen_name": handle, "name": handle.to_uppercase() } })
}

fn tweet_item(id: u64, author: u64, handle: &str) -> serde_json::Value {
    json!({
        "__typename": "TimelineTweet",
        "tweet_results": { "result": {
            "__typename": "Tweet",
            "rest_id": id.to_string(),
            "core": { "user_results": { "result": user(author, handle) } },
            "details": { "full_text": format!("post {id}") },
            "legacy": { "conversation_id_str": "1" }
        } }
    })
}

#[test]
fn slim_posts_keep_media_and_hide_its_link() {
    let response = json!({ "data": { "tweet_result_by_rest_id": { "result": {
        "__typename": "Tweet",
        "rest_id": "5",
        "core": { "user_results": { "result": user(1, "a") } },
        "details": { "full_text": "look https://t.co/m" },
        "media_entities2": [ {
            "indices": [5, 19],
            "media_url_https": "https://pbs.twimg.com/media/HZio.jpg",
            "original_info": { "width": 1080, "height": 2372 },
            "type": "photo"
        } ]
    } } } });
    let post = single_tweet(&response).expect("a post");
    assert_eq!(post.tweet.text.text().trim_end(), "look");
    assert_eq!(post.tweet.media.len(), 1);
    assert_eq!(post.tweet.media[0].key, "HZio");
    assert_eq!(
        (post.tweet.media[0].width, post.tweet.media[0].height),
        (1080, 2372)
    );
}

#[test]
fn profile_reads_header_fields() {
    let response = json!({ "data": { "user_result_by_screen_name": { "result": {
        "__typename": "User",
        "rest_id": "11",
        "core": { "screen_name": "zed", "name": "Zed", "created_at_ms": 1_300_000_000_000_u64 },
        "banner": { "image_url": "https://pbs.twimg.com/profile_banners/11/1" },
        "verification": { "is_blue_verified": true, "verified_type": "Business" },
        "profile_image_shape": "Square",
        "profile_bio": { "description": "bio", "entities": { "url": { "urls": [ { "expanded_url": "https://zed.dev", "display_url": "zed.dev", "url": "https://t.co/z" } ] } } },
        "location": { "location": "Tokyo" },
        "pinned_items": { "tweet_ids_str": ["99"] },
        "legacy": { "can_dm": true },
        "relationship_perspectives": { "blocking": true }
    } } } });
    let user = profile(&response, "zed").expect("a profile");
    assert_eq!(user.id, UserId::new(11));
    assert_eq!(user.verification, Verification::Business);
    assert!(user.square);
    assert!(user.can_dm);
    assert!(user.relationship.blocking);
    assert_eq!(
        user.website.as_ref().map(|site| site.display.as_str()),
        Some("zed.dev")
    );
    assert_eq!(user.location, "Tokyo");
    assert_eq!(user.pinned, [TweetId::new(99)]);
    assert!(user.joined_at.is_some());
}

#[test]
fn unavailable_profiles_become_errors() {
    let suspended = json!({ "data": { "user_result_by_screen_name": { "result": { "__typename": "UserUnavailable", "unavailable_reason": "Suspended" } } } });
    assert!(matches!(profile(&suspended, "x"), Err(Error::Denied(_))));
    assert!(matches!(
        profile(&json!({ "data": {} }), "x"),
        Err(Error::Missing(_))
    ));
}

#[test]
fn conversation_keeps_focal_and_reply_threads() {
    let response = json!({ "data": {
        "tweet_result_by_rest_id": { "result": tweet_item(10, 1, "slim")["tweet_results"]["result"] },
        "threaded_conversation_with_injections_v2": { "instructions": [
            { "__typename": "TimelineAddEntries", "entries": [
                { "entry_id": "tweet-10", "content": { "__typename": "TimelineTimelineItem", "content": tweet_item(10, 1, "op") } },
                { "entry_id": "conversationthread-11", "content": { "__typename": "TimelineTimelineModule", "display_type": "VerticalConversation", "items": [
                    { "entry_id": "conversationthread-11-tweet-11", "item": { "content": tweet_item(11, 2, "replier") } },
                    { "entry_id": "conversationthread-11-cursor-showmore-1", "item": { "content": { "__typename": "TimelineTimelineCursor", "cursor_type": "ShowMore", "value": "MORE" } } }
                ] } },
                { "entry_id": "cursor-bottom-1", "content": { "__typename": "TimelineTimelineCursor", "cursor_type": "Bottom", "value": "NEXT" } }
            ] }
        ] }
    } });
    let found = conversation(&response, TweetId::new(10));
    assert_eq!(
        found
            .focal
            .map(|post| (post.tweet.id, post.tweet.author.handle.clone())),
        Some((TweetId::new(10), "op".to_owned()))
    );
    assert_eq!(found.page.entries.len(), 2);
    let Entry::Thread(thread) = &found.page.entries[1] else {
        panic!("expected a thread");
    };
    assert_eq!(thread.posts[0].tweet.author.handle, "replier");
    assert_eq!(
        thread.more.as_ref().map(|cursor| cursor.0.as_str()),
        Some("MORE")
    );
}

#[test]
fn notifications_parse_messages_users_and_targets() {
    let response = json!({ "data": { "viewer_v2": { "user_results": { "result": { "notification_timeline": { "timeline": { "instructions": [
        { "__typename": "TimelineAddEntries", "entries": [
            { "entry_id": "notification-AAA", "content": { "__typename": "TimelineTimelineItem", "content": {
                "__typename": "TimelineNotification",
                "icon": "heart_icon",
                "rich_message": { "text": "Ann and 2 others liked your post", "entities": [
                    { "from_index": 0, "to_index": 3, "ref": { "__typename": "TimelineRichTextUser", "user_results": { "rest_id": "21" } } }
                ] },
                "template": { "__typename": "TimelineNotificationAggregateUserActions",
                    "from_users": [ { "__typename": "TimelineNotificationUserRef", "id_results": { "result": user(21, "ann") } } ],
                    "target_objects": [ { "__typename": "TimelineNotificationTweetRef", "id_results": { "result": tweet_item(30, 1, "me")["tweet_results"]["result"] } } ]
                },
                "timestamp_ms": "1765000000000"
            } } }
        ] }
    ] } } } } } } });
    let page = timeline(&response);
    let Entry::Notification(notification) = &page.entries[0] else {
        panic!("expected a notification");
    };
    assert_eq!(notification.id, "notification-AAA");
    assert_eq!(notification.kind, NotificationKind::Like);
    assert_eq!(notification.users[0].handle, "ann");
    assert_eq!(notification.tweets[0].id, TweetId::new(30));
    assert!(matches!(
        notification.message.spans()[0].mark,
        Mark::Mention { .. }
    ));
    assert_eq!(
        notification.at.map(|at| at.as_millisecond()),
        Some(1_765_000_000_000)
    );
}

#[test]
fn notifications_newer_than_the_unread_mark_are_unread() {
    let notice = |entry: &str, sort: &str| {
        json!({ "entry_id": entry, "sort_index": sort, "content": { "__typename": "TimelineTimelineItem", "content": {
            "__typename": "TimelineNotification",
            "icon": "heart_icon",
            "message": { "text": entry },
            "timestamp_ms": "1765000000000"
        } } })
    };
    let unread = |marks: &[serde_json::Value]| -> Vec<bool> {
        let mut instructions = vec![
            json!({ "__typename": "TimelineAddEntries", "entries": [ notice("notification-A", "30"), notice("notification-B", "20"), notice("notification-C", "10") ] }),
        ];
        instructions.extend_from_slice(marks);
        let response = json!({ "data": { "viewer_v2": { "user_results": { "result": { "notification_timeline": { "timeline": { "instructions": instructions } } } } } } });
        timeline(&response)
            .entries
            .iter()
            .map(|entry| matches!(entry, Entry::Notification(notification) if notification.unread))
            .collect()
    };
    let mark = json!({ "__typename": "TimelineMarkEntriesUnreadGreaterThanSortIndex", "sort_index": "15" });
    let clear = json!({ "__typename": "TimelineClearEntriesUnreadState" });
    assert_eq!(unread(std::slice::from_ref(&mark)), [true, true, false]);
    assert_eq!(
        unread(&[
            json!({ "type": "TimelineMarkEntriesUnreadGreaterThanSortIndex", "sortIndex": 25 })
        ]),
        [true, false, false]
    );
    assert_eq!(unread(&[clear.clone(), mark.clone()]), [true, true, false]);
    assert_eq!(unread(&[mark, clear]), [false, false, false]);
    assert_eq!(unread(&[]), [false, false, false]);
}

#[test]
fn notification_times_read_millis_and_rfc3339() {
    for stamp in [
        json!("1765000000000"),
        json!(1_765_000_000_000_u64),
        json!("2025-12-06T05:46:40Z"),
    ] {
        let response = json!({ "data": { "viewer_v2": { "user_results": { "result": { "notification_timeline": { "timeline": { "instructions": [
            { "__typename": "TimelineAddEntries", "entries": [
                { "entry_id": "notification-AAA", "content": { "__typename": "TimelineTimelineItem", "content": {
                    "__typename": "TimelineNotification",
                    "icon": "heart_icon",
                    "message": { "text": "Ann liked your post" },
                    "timestamp_ms": stamp
                } } }
            ] }
        ] } } } } } } });
        let page = timeline(&response);
        let Entry::Notification(notification) = &page.entries[0] else {
            panic!("expected a notification");
        };
        assert_eq!(
            notification.at.map(|at| at.as_millisecond()),
            Some(1_765_000_000_000),
            "{stamp}"
        );
    }
}

#[test]
fn small_responses_parse() {
    let found = typeahead(
        &json!({ "data": { "viewer": { "search_search_by_raw_query": { "global_search_typeahead": { "items": [
        { "__typename": "TypeaheadQuerySuggestionItem", "query": "rust" },
        { "__typename": "TypeaheadUserItem", "user_results": { "result": user(5, "rustlang") } }
    ] } } } } }),
    );
    assert_eq!(found.queries, ["rust"]);
    assert_eq!(found.users[0].handle, "rustlang");
    let counts = badge_counts(
        &json!({ "data": { "viewer_v2": { "user_results": { "result": { "badge_counts": { "ntab_unread_count": 4, "xchat_unread_count": 2 } } } } } }),
    );
    assert_eq!((counts.notifications, counts.chats), (4, 2));
    let found = users(
        &json!({ "data": { "users": [ { "result": user(1, "a") }, { "result": { "__typename": "UserUnavailable" } } ] } }),
    );
    assert_eq!(found.len(), 1);
}
