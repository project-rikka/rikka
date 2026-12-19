use serde_json::{Value, json};
use twitter_core::UserId;

use crate::operation::{self, GraphqlRequest};

const TYPEAHEAD_COUNT: u32 = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InboxCursor {
    pub cursor_id: String,
    pub graph_snapshot_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParticipantKey {
    pub user: UserId,
    pub wrapped_key: String,
    pub public_key_version: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionSignature {
    pub message_id: String,
    pub encoded_detail: String,
    pub signature: String,
    pub signature_version: String,
    pub public_key_version: String,
    pub signing_public_key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageCreate {
    pub conversation: String,
    pub message_id: String,
    pub encoded_event: String,
    pub encoded_signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyChange {
    pub conversation: String,
    pub version: String,
    pub participants: Vec<ParticipantKey>,
    pub signature: ActionSignature,
}

#[must_use]
pub fn initial_page() -> GraphqlRequest {
    GraphqlRequest::new(operation::CHAT_INITIAL_PAGE, json!({}))
}

#[must_use]
pub fn inbox_page(cursor: &InboxCursor) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::CHAT_INBOX_PAGE,
        json!({
            "continue_cursor": {
                "cursor_id": cursor.cursor_id,
                "graph_snapshot_id": cursor.graph_snapshot_id,
            },
        }),
    )
}

#[must_use]
pub fn events_page(max_local_sequence_id: &str) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::CHAT_EVENTS_PAGE,
        json!({ "continue_cursor": { "max_local_sequence_id": max_local_sequence_id } }),
    )
}

#[must_use]
pub fn conversation_page(
    conversation: &str,
    before_sequence_id: &str,
    min_key_version: &str,
) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::CHAT_CONVERSATION_PAGE,
        json!({
            "conversation_id": conversation,
            "min_local_sequence_id": before_sequence_id,
            "min_conversation_key_version": min_key_version,
        }),
    )
}

#[must_use]
pub fn public_keys(users: &[UserId], with_vault: bool) -> GraphqlRequest {
    let ids: Vec<String> = users.iter().map(ToString::to_string).collect();
    GraphqlRequest::new(
        operation::CHAT_PUBLIC_KEYS,
        json!({ "ids": ids, "include_juicebox_tokens": with_vault }),
    )
}

#[must_use]
pub fn chat_users(users: &[UserId]) -> GraphqlRequest {
    let ids: Vec<String> = users.iter().map(ToString::to_string).collect();
    GraphqlRequest::new(operation::CHAT_USERS, json!({ "ids": ids }))
}

#[must_use]
pub fn chat_typeahead(query: &str) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::CHAT_TYPEAHEAD,
        json!({ "query": query, "max_count": TYPEAHEAD_COUNT }),
    )
}

#[must_use]
pub fn send_message(message: &MessageCreate) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::CHAT_SEND_MESSAGE,
        json!({
            "conversation_id": message.conversation,
            "message_id": message.message_id,
            "encoded_message_create_event": message.encoded_event,
            "encoded_message_event_signature": message.encoded_signature,
        }),
    )
}

#[must_use]
pub fn send_event(encoded_event: &str) -> GraphqlRequest {
    GraphqlRequest::new(
        operation::CHAT_SEND_EVENT,
        json!({ "encoded_message_event": encoded_event }),
    )
}

#[must_use]
pub fn add_conversation_keys(change: &KeyChange) -> GraphqlRequest {
    let participants: Vec<Value> = change
        .participants
        .iter()
        .map(|participant| {
            json!({
                "user_id": participant.user.to_string(),
                "encrypted_conversation_key": participant.wrapped_key,
                "public_key_version": participant.public_key_version,
            })
        })
        .collect();
    let signature = &change.signature;
    GraphqlRequest::new(
        operation::CHAT_ADD_KEYS,
        json!({
            "conversation_id": change.conversation,
            "conversation_key_version": change.version,
            "conversation_participant_keys": participants,
            "action_signatures": [{
                "message_id": signature.message_id,
                "encoded_message_event_detail": signature.encoded_detail,
                "message_event_signature": {
                    "signature": signature.signature,
                    "signature_version": signature.signature_version,
                    "public_key_version": signature.public_key_version,
                    "signing_public_key": signature.signing_public_key,
                },
            }],
        }),
    )
}
