use std::sync::Arc;

use serde_json::Value;
use twitter_core::{Error, Result, User, UserId};

use crate::json::{array, at, flag, id, owned, text, typename};
use crate::parse::user::user_result;
use crate::xchat::requests::InboxCursor;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InboxPage {
    pub conversations: Vec<InboxConversation>,
    pub next: Option<InboxCursor>,
    pub events: EventsPage,
    pub newest_sequence_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InboxConversation {
    pub id: String,
    pub group: Option<Group>,
    pub muted: bool,
    pub archived: bool,
    pub members: Vec<UserId>,
    pub users: Vec<Arc<User>>,
    pub latest_events: Vec<String>,
    pub key_events: Vec<String>,
    pub read_events: Vec<String>,
    pub has_more: bool,
    pub latest_sequence_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    pub name: Option<String>,
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventsPage {
    pub events: Vec<String>,
    pub next: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConversationPage {
    pub events: Vec<String>,
    pub key_events: Vec<String>,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicKeys {
    pub user: UserId,
    pub version: String,
    pub identity_key: String,
    pub signing_key: Option<String>,
    pub vault: Option<Vault>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vault {
    pub configuration: String,
    pub tokens: Vec<(String, String)>,
    pub max_guesses: Option<u64>,
}

fn strings(value: &Value, path: &[&str]) -> Vec<String> {
    match at(value, path) {
        Some(Value::String(single)) if !single.is_empty() => vec![single.clone()],
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

fn root<'a>(response: &'a Value, field: &str) -> Result<&'a Value> {
    at(response, &["data", field]).ok_or_else(|| Error::unreadable(format!("no {field}")))
}

fn refused(result: &Value) -> Result<()> {
    match owned(result, &["error_code"]) {
        Some(code) if code != "0" && !code.eq_ignore_ascii_case("none") => Err(Error::Refused {
            code: code.parse().unwrap_or(0),
            message: code,
        }),
        _ => Ok(()),
    }
}

fn events_page(page: &Value) -> EventsPage {
    EventsPage {
        events: strings(page, &["encoded_message_events"]),
        next: if flag(page, &["cursor", "pull_finished"]) {
            None
        } else {
            owned(page, &["cursor", "max_local_sequence_id"])
        },
    }
}

fn inbox_cursor(page: &Value) -> Option<InboxCursor> {
    let cursor = at(page, &["inboxCursor"]).or_else(|| at(page, &["cursor"]))?;
    if flag(cursor, &["inbox_exhausted"]) {
        return None;
    }
    Some(InboxCursor {
        cursor_id: owned(cursor, &["cursor_id"])?,
        graph_snapshot_id: owned(cursor, &["graph_snapshot_id"]).unwrap_or_default(),
    })
}

fn conversation(item: &Value) -> Option<InboxConversation> {
    let detail = at(item, &["conversation_detail"])?;
    let conversation_id = owned(detail, &["conversation_id"])?;
    let group = (typename(detail) == "XChatGroupConversationDetail").then(|| Group {
        name: owned(detail, &["group_metadata", "group_name"]),
        avatar: owned(detail, &["group_metadata", "group_avatar_url"]),
    });
    let users: Vec<Arc<User>> = array(detail, &["participants_results"])
        .iter()
        .chain(array(detail, &["group_members_results"]))
        .filter_map(user_result)
        .collect();
    let mut members: Vec<UserId> = array(detail, &["group_members_results"])
        .iter()
        .chain(array(detail, &["participants_results"]))
        .filter_map(|member| id(member, &["rest_id"]))
        .collect();
    members.sort_unstable();
    members.dedup();
    let read_events = array(item, &["latest_read_events_per_participant"])
        .iter()
        .filter_map(|read| owned(read, &["latest_mark_conversation_read_event"]))
        .collect();
    Some(InboxConversation {
        id: conversation_id,
        group,
        muted: flag(detail, &["is_muted"]),
        archived: flag(detail, &["is_archived"]),
        members,
        users,
        latest_events: strings(item, &["latest_message_events"]),
        key_events: strings(item, &["latest_conversation_key_change_events"]),
        read_events,
        has_more: flag(item, &["has_more"]),
        latest_sequence_id: owned(item, &["latest_message_sequence_id"]),
    })
}

fn inbox(page: &Value) -> InboxPage {
    InboxPage {
        conversations: array(page, &["items"])
            .iter()
            .filter(|item| !flag(item, &["is_deleted_by_viewer"]))
            .filter_map(conversation)
            .collect(),
        next: inbox_cursor(page),
        events: events_page(page),
        newest_sequence_id: owned(page, &["max_user_sequence_id"]),
    }
}

pub fn initial_page(response: &Value) -> Result<InboxPage> {
    root(response, "get_initial_chat_page").map(inbox)
}

pub fn inbox_page(response: &Value) -> Result<InboxPage> {
    root(response, "get_inbox_page").map(|page| InboxPage {
        events: EventsPage::default(),
        ..inbox(page)
    })
}

pub fn events(response: &Value) -> Result<EventsPage> {
    let page = root(response, "get_message_events_page")?;
    refused(page)?;
    Ok(events_page(page))
}

pub fn conversation_page(response: &Value) -> Result<ConversationPage> {
    let page = root(response, "get_conversation_page")?;
    Ok(ConversationPage {
        events: strings(page, &["encoded_message_events"]),
        key_events: strings(page, &["missing_conversation_key_change_events"]),
        has_more: flag(page, &["has_more"]),
    })
}

fn vault(map: &Value) -> Option<Vault> {
    let configuration = owned(map, &["key_store_token_map_json"])?;
    let tokens = array(map, &["token_map"])
        .iter()
        .filter_map(|entry| Some((owned(entry, &["key"])?, owned(entry, &["value", "token"])?)))
        .collect();
    Some(Vault {
        configuration,
        tokens,
        max_guesses: crate::json::number(map, &["max_guess_count"]),
    })
}

fn version_rank(version: &str) -> (bool, u64) {
    version
        .parse::<u64>()
        .map_or((false, 0), |number| (true, number))
}

pub fn public_keys(response: &Value) -> Vec<PublicKeys> {
    let results = at(response, &["data", "user_results_by_rest_ids"])
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    results
        .iter()
        .filter_map(|entry| {
            let user: UserId =
                id(entry, &["rest_id"]).or_else(|| id(entry, &["result", "rest_id"]))?;
            let keys = at(entry, &["result", "get_public_keys"])?;
            array(keys, &["public_keys_with_token_map"])
                .iter()
                .filter_map(|record| {
                    let metadata = at(record, &["public_key_with_metadata"])?;
                    Some(PublicKeys {
                        user,
                        version: owned(metadata, &["version"])?,
                        identity_key: owned(metadata, &["public_key", "public_key"])?,
                        signing_key: owned(metadata, &["public_key", "signing_public_key"]),
                        vault: at(record, &["token_map"]).and_then(vault),
                    })
                })
                .max_by_key(|record| version_rank(&record.version))
        })
        .collect()
}

pub fn chat_users(response: &Value) -> Vec<Arc<User>> {
    array(response, &["data", "get_member_results", "results"])
        .iter()
        .filter_map(|result| at(result, &["member_results"]))
        .filter_map(user_result)
        .collect()
}

fn collect_users(value: &Value, found: &mut Vec<Arc<User>>) {
    match value {
        Value::Object(map) => {
            if let Some(results) = map.get("user_results") {
                found.extend(user_result(results));
                return;
            }
            map.values().for_each(|child| collect_users(child, found));
        }
        Value::Array(items) => items.iter().for_each(|child| collect_users(child, found)),
        _ => {}
    }
}

pub fn chat_typeahead(response: &Value) -> Vec<Arc<User>> {
    let mut found = Vec::new();
    if let Some(data) = at(response, &["data"]) {
        collect_users(data, &mut found);
    }
    found
}

pub fn sent_message(response: &Value) -> Result<Option<String>> {
    let result = root(response, "xchat_send_create_message_event")?;
    refused(result)?;
    Ok(owned(result, &["encoded_message_event"]))
}

pub fn sent_event(response: &Value) -> Result<Option<String>> {
    let result = root(response, "xchat_send_message_event")?;
    refused(result)?;
    Ok(owned(result, &["encoded_message_event"]))
}

pub fn added_keys(response: &Value) -> Result<Option<String>> {
    let result = root(response, "xchat_add_encrypted_conversation_key")?;
    refused(result)?;
    Ok(text(result, &["conversation_key_change_sequence_id"]).map(str::to_owned))
}
