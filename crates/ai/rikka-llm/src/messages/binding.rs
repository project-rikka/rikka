use std::collections::HashSet;
use std::sync::LazyLock;

use rikka_net::StatusCode;
use rikka_sync::Mutex;
use serde_json::{Value, json};

use crate::failure::Failure;
use crate::messages::thread::Key;

pub(super) const BETA: &str = "thinking-binding-controls-2026-08-01";

const MISMATCH: &str = "block is bound to a different conversation";

static RELAXED: LazyLock<Mutex<HashSet<Key>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Binding {
    Checked,
    Relaxed,
}

impl Binding {
    pub(super) fn of(conversation: Option<&Key>) -> Binding {
        match conversation.is_some_and(|key| RELAXED.lock().contains(key)) {
            true => Binding::Relaxed,
            false => Binding::Checked,
        }
    }

    pub(super) fn relax(conversation: Option<&Key>) -> Binding {
        if let Some(key) = conversation {
            RELAXED.lock().insert(key.clone());
        }
        Binding::Relaxed
    }

    pub(super) fn apply(self, body: &mut Value) {
        if self == Binding::Checked {
            return;
        }
        match body["thinking"]["type"].as_str() {
            None | Some("adaptive") => {
                body["thinking"]["type"] = json!("adaptive");
                body["thinking"]["block_binding"] =
                    json!({ "prefix_mismatch_behavior": "drop_block" });
            }
            Some(_) => remove_thinking(body),
        }
    }
}

pub(super) fn is_mismatch(failure: &Failure) -> bool {
    failure.refusal().is_some_and(|refusal| {
        refusal.status == StatusCode::BAD_REQUEST && refusal.message.contains(MISMATCH)
    })
}

fn remove_thinking(body: &mut Value) {
    let Some(messages) = body["messages"].as_array_mut() else {
        return;
    };
    messages.retain_mut(|message| match message["content"].as_array_mut() {
        Some(blocks) => {
            blocks.retain(|block| {
                !matches!(
                    block["type"].as_str(),
                    Some("thinking" | "redacted_thinking")
                )
            });
            !blocks.is_empty()
        }
        None => true,
    });
}
