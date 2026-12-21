use std::sync::Arc;

use serde_json::Value;
use twitter_core::{Context, Cursor, Entry, Page, Thread};

use crate::json::{array, at, find_object, number, owned, text, typename};
use crate::parse::list::list;
use crate::parse::notification::notification;
use crate::parse::trend::trend;
use crate::parse::tweet::post;
use crate::parse::user::user_result;

const SKIPPED_MODULES: [&str; 6] = [
    "who-to-follow",
    "who-to-subscribe",
    "promoted",
    "tweetdetailrelatedtweets",
    "superfollows",
    "pivot",
];

const CONVERSATION_MODULES: [&str; 4] = [
    "conversationthread",
    "homeConversation",
    "profile-conversation",
    "conversation",
];

#[must_use]
pub(crate) fn page(response: &Value) -> Page {
    let mut page = Page::default();
    let Some(timeline) = find_object(response, "instructions") else {
        return page;
    };
    let instructions = array(timeline, &["instructions"]);
    let unread_above = unread_above(instructions);
    for instruction in instructions {
        match typename(instruction) {
            "TimelineAddEntries" => {
                for entry in array(instruction, &["entries"]) {
                    add(&mut page, entry, false, unread_above);
                }
            }
            "TimelinePinEntry" => {
                if let Some(entry) = at(instruction, &["entry"]) {
                    add(&mut page, entry, true, unread_above);
                }
            }
            "TimelineReplaceEntry" => {
                if let Some(entry) = at(instruction, &["entry"]) {
                    add(&mut page, entry, false, unread_above);
                }
            }
            "TimelineAddToModule" => {
                let key = owned(instruction, &["module_entry_id"])
                    .or_else(|| owned(instruction, &["moduleEntryId"]))
                    .unwrap_or_default();
                let items = array(instruction, &["module_items"]);
                let items = if items.is_empty() {
                    array(instruction, &["moduleItems"])
                } else {
                    items
                };
                if let Some(thread) = thread(&key, items) {
                    page.entries.push(Entry::Thread(thread));
                }
            }
            _ => {}
        }
    }
    page
}

fn unread_above(instructions: &[Value]) -> Option<u64> {
    let mut unread_above = None;
    for instruction in instructions {
        match typename(instruction) {
            "TimelineMarkEntriesUnreadGreaterThanSortIndex" => {
                unread_above = sort_index(instruction);
            }
            "TimelineClearEntriesUnreadState" => unread_above = None,
            _ => {}
        }
    }
    unread_above
}

fn sort_index(value: &Value) -> Option<u64> {
    number(value, &["sort_index"]).or_else(|| number(value, &["sortIndex"]))
}

fn entry_id(entry: &Value) -> &str {
    text(entry, &["entry_id"])
        .or_else(|| text(entry, &["entryId"]))
        .unwrap_or_default()
}

fn add(page: &mut Page, entry: &Value, pinned: bool, unread_above: Option<u64>) {
    let id = entry_id(entry);
    let unread = unread_above
        .zip(sort_index(entry))
        .is_some_and(|(mark, index)| index > mark);
    let Some(content) = at(entry, &["content"]) else {
        return;
    };
    match typename(content) {
        "TimelineTimelineCursor" => match cursor(content) {
            Some((kind, value)) if kind == "Top" => page.top = Some(value),
            Some((kind, value)) if kind == "Bottom" => page.bottom = Some(value),
            Some((_, value)) => page.entries.push(Entry::More(value)),
            None => {}
        },
        "TimelineTimelineItem" => {
            if let Some(inner) = item_content(content)
                && let Some(mut entry) = item(id, inner, pinned)
            {
                if let Entry::Notification(notification) = &mut entry {
                    notification.unread = unread;
                }
                page.entries.push(entry);
            }
        }
        "TimelineTimelineModule" => module(page, id, content),
        _ => {}
    }
}

fn item_content(item: &Value) -> Option<&Value> {
    at(item, &["content"]).or_else(|| at(item, &["itemContent"]))
}

fn cursor(content: &Value) -> Option<(String, Cursor)> {
    let kind = owned(content, &["cursor_type"]).or_else(|| owned(content, &["cursorType"]))?;
    let value = owned(content, &["value"])?;
    Some((kind, Cursor(value)))
}

fn promoted(content: &Value) -> bool {
    at(content, &["promotedMetadata"]).is_some() || at(content, &["promoted_metadata"]).is_some()
}

fn item(id: &str, content: &Value, pinned: bool) -> Option<Entry> {
    if promoted(content) {
        return None;
    }
    match typename(content) {
        "TimelineTweet" => {
            let mut post = post(at(content, &["tweet_results"])?)?;
            let social = at(content, &["social_context"]);
            let pin = pinned
                || social.is_some_and(|social| text(social, &["context_type"]) == Some("Pin"));
            if pin {
                post.context = Some(Context::Pinned);
            } else if post.context.is_none()
                && let Some(text) = social.and_then(|social| owned(social, &["text"]))
            {
                post.context = Some(Context::Social(text));
            }
            Some(Entry::Post(post))
        }
        "TimelineUser" => Some(Entry::User(user_result(at(content, &["user_results"])?)?)),
        "TimelineTrend" => Some(Entry::Trend(trend(content)?)),
        "TimelineTwitterList" => Some(Entry::List(Arc::new(list(at(content, &["list"])?)?))),
        "TimelineNotification" => Some(Entry::Notification(notification(id, content)?)),
        "TimelineTimelineCursor" => cursor(content).map(|(_, value)| Entry::More(value)),
        _ => None,
    }
}

fn module(page: &mut Page, id: &str, content: &Value) {
    if SKIPPED_MODULES.iter().any(|prefix| id.starts_with(prefix)) {
        return;
    }
    let items = array(content, &["items"]);
    let conversation = text(content, &["display_type"]) == Some("VerticalConversation")
        || CONVERSATION_MODULES
            .iter()
            .any(|prefix| id.starts_with(prefix));
    if conversation {
        if let Some(thread) = thread(id, items) {
            page.entries.push(Entry::Thread(thread));
        }
        return;
    }
    for module_item in items {
        if let Some(inner) = at(module_item, &["item"]).and_then(item_content)
            && let Some(entry) = item(entry_id(module_item), inner, false)
        {
            page.entries.push(entry);
        }
    }
}

fn thread(key: &str, items: &[Value]) -> Option<Thread> {
    let mut posts = Vec::new();
    let mut more = None;
    for module_item in items {
        let Some(inner) = at(module_item, &["item"]).and_then(item_content) else {
            continue;
        };
        match item(entry_id(module_item), inner, false) {
            Some(Entry::Post(post)) => posts.push(post),
            Some(Entry::More(cursor)) => more = Some(cursor),
            _ => {}
        }
    }
    (!posts.is_empty() || more.is_some()).then(|| Thread {
        key: key.to_owned(),
        posts,
        more,
    })
}
