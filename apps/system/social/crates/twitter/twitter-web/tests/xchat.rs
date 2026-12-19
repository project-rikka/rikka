use serde_json::json;
use twitter_core::UserId;
use twitter_web::Method;
use twitter_web::xchat::{self, InboxCursor, responses};

#[test]
fn chat_operations_post_their_variables_to_the_chat_endpoint() {
    let request = xchat::conversation_page("1:2", "100", "7");
    assert_eq!(request.method(), Method::Post);
    assert_eq!(
        request.url(),
        "https://api.x.com/graphql/GX9ZijkxG8AqRMQVD7hMnQ/GetConversationPageQuery"
    );
    assert_eq!(
        request.operation.path(),
        "/graphql/GX9ZijkxG8AqRMQVD7hMnQ/GetConversationPageQuery"
    );
    assert_eq!(
        request.body(),
        Some(json!({
            "variables": {
                "conversation_id": "1:2",
                "min_local_sequence_id": "100",
                "min_conversation_key_version": "7",
            }
        }))
    );
    let cursor = InboxCursor {
        cursor_id: "c".to_owned(),
        graph_snapshot_id: "g".to_owned(),
    };
    assert_eq!(
        xchat::inbox_page(&cursor).body().expect("a body")["variables"]["continue_cursor"],
        json!({ "cursor_id": "c", "graph_snapshot_id": "g" })
    );
}

fn user(id: &str, handle: &str) -> serde_json::Value {
    json!({
        "__typename": "UserResults",
        "rest_id": id,
        "result": {
            "__typename": "User",
            "rest_id": id,
            "core": { "name": handle.to_uppercase(), "screen_name": handle },
            "avatar": { "image_url": format!("https://pbs.twimg.com/{handle}_normal.jpg") },
        }
    })
}

#[test]
fn the_initial_page_carries_conversations_cursors_and_events() {
    let response = json!({
        "data": { "get_initial_chat_page": {
            "items": [
                {
                    "conversation_detail": {
                        "__typename": "XChatDirectConversationDetail",
                        "conversation_id": "1:2",
                        "is_muted": true,
                        "participants_results": [user("1", "me"), user("2", "friend")],
                    },
                    "latest_message_events": ["AAA=", "BBB="],
                    "latest_conversation_key_change_events": ["KKK="],
                    "latest_read_events_per_participant": [
                        { "participant_id_results": { "rest_id": "2" }, "latest_mark_conversation_read_event": "RRR=" }
                    ],
                    "has_more": true,
                    "latest_message_sequence_id": "55",
                },
                {
                    "conversation_detail": {
                        "__typename": "XChatGroupConversationDetail",
                        "conversation_id": "g9",
                        "group_metadata": { "group_name": "Friends" },
                        "group_members_results": [{ "rest_id": "3" }, { "rest_id": "1" }],
                    },
                    "is_deleted_by_viewer": false,
                },
                { "conversation_detail": { "conversation_id": "gone" }, "is_deleted_by_viewer": true },
            ],
            "inboxCursor": { "__typename": "XChatGetInboxPageContinueCursor", "cursor_id": "next", "graph_snapshot_id": "snap" },
            "cursor": { "__typename": "XChatGetMessageEventsPageContinueCursor", "max_local_sequence_id": "56" },
            "encoded_message_events": ["EEE="],
        }}
    });
    let page = responses::initial_page(&response).expect("an inbox page");
    assert_eq!(page.conversations.len(), 2);
    let direct = &page.conversations[0];
    assert_eq!(direct.id, "1:2");
    assert!(direct.muted && direct.has_more && direct.group.is_none());
    assert_eq!(direct.members, vec![UserId::new(1), UserId::new(2)]);
    assert_eq!(direct.users[1].handle, "friend");
    assert_eq!(direct.latest_events, vec!["AAA=", "BBB="]);
    assert_eq!(direct.key_events, vec!["KKK="]);
    assert_eq!(direct.read_events, vec!["RRR="]);
    assert_eq!(direct.latest_sequence_id.as_deref(), Some("55"));
    let group = &page.conversations[1];
    assert_eq!(
        group.group.as_ref().and_then(|group| group.name.as_deref()),
        Some("Friends")
    );
    assert_eq!(group.members, vec![UserId::new(1), UserId::new(3)]);
    assert_eq!(
        page.next,
        Some(InboxCursor {
            cursor_id: "next".to_owned(),
            graph_snapshot_id: "snap".to_owned()
        })
    );
    assert_eq!(page.events.events, vec!["EEE="]);
    assert_eq!(page.events.next.as_deref(), Some("56"));
}

#[test]
fn a_finished_pull_has_no_next_cursor_and_error_codes_refuse() {
    let finished = json!({ "data": { "get_message_events_page": {
        "cursor": { "pull_finished": true }, "encoded_message_events": []
    }}});
    assert_eq!(responses::events(&finished).expect("a page").next, None);
    let refused = json!({ "data": { "xchat_send_message_event": { "error_code": "ConversationKeyOutOfDate" } } });
    assert!(responses::sent_event(&refused).is_err());
}

#[test]
fn public_keys_keep_the_newest_version_with_its_vault() {
    let response = json!({ "data": { "user_results_by_rest_ids": [{
        "rest_id": "7",
        "result": { "__typename": "User", "get_public_keys": {
            "__typename": "GetPublicKeysResult",
            "public_keys_with_token_map": [
                { "public_key_with_metadata": { "version": "2", "public_key": { "public_key": "old", "signing_public_key": "olds" } } },
                {
                    "public_key_with_metadata": { "version": "10", "public_key": { "public_key": "new", "signing_public_key": "news" } },
                    "token_map": {
                        "key_store_token_map_json": "{\"realms\":[]}",
                        "max_guess_count": 20,
                        "token_map": [{ "key": "aa", "value": { "token": "t1", "address": "https://r/" } }],
                    },
                },
            ],
        }},
    }]}});
    let keys = responses::public_keys(&response);
    assert_eq!(keys.len(), 1);
    let newest = &keys[0];
    assert_eq!(
        (newest.user, newest.version.as_str()),
        (UserId::new(7), "10")
    );
    assert_eq!(newest.identity_key, "new");
    assert_eq!(newest.signing_key.as_deref(), Some("news"));
    let vault = newest.vault.as_ref().expect("a vault");
    assert_eq!(vault.tokens, vec![("aa".to_owned(), "t1".to_owned())]);
    assert_eq!(vault.max_guesses, Some(20));
}
