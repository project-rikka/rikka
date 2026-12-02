use std::time::Instant;

use discord_core::{Abilities, ChannelId, Ready, Update};
use discord_state::{Moment, Outcome, State};
use serde_json::{Value, json};

const START: i64 = 1_700_000_000_000;
const VIEW: u64 = 1 << 10;
const SEND: u64 = 1 << 11;
const READ: u64 = 1 << 16;
const ADMINISTRATOR: u64 = 1 << 3;

fn at(unix_ms: i64) -> Moment {
    Moment {
        unix_ms,
        instant: Instant::now(),
    }
}

fn guild(everyone: u64, overwrites: Value, member: Value) -> Value {
    json!({
        "id": "10",
        "name": "Home",
        "owner_id": "1",
        "roles": [
            {"id": "10", "permissions": everyone.to_string()},
            {"id": "11", "permissions": "0"}
        ],
        "channels": [
            {"id": "20", "type": 0, "guild_id": "10", "name": "general",
             "permission_overwrites": overwrites}
        ],
        "members": [member]
    })
}

fn member(roles: &[&str]) -> Value {
    json!({"user": {"id": "100", "username": "me"}, "roles": roles})
}

fn ready_payload(guild: &Value) -> String {
    json!({
        "user": {"id": "100", "username": "me"},
        "session_id": "session",
        "guilds": [guild],
        "private_channels": [{"id": "30", "type": 1, "recipient_ids": ["7"]}],
        "read_state": {"entries": [], "partial": false}
    })
    .to_string()
}

fn ready(outcome: &Outcome) -> Option<&Ready> {
    outcome.updates.iter().find_map(|update| match update {
        Update::Ready(ready) => Some(&**ready),
        _ => None,
    })
}

fn signed_in(guild: &Value) -> (State, Ready) {
    let mut state = State::new(at(START));
    assert!(
        state
            .dispatch("READY", &ready_payload(guild), at(START))
            .updates
            .is_empty()
    );
    let outcome = state.dispatch("READY_SUPPLEMENTAL", "{}", at(START));
    let ready = ready(&outcome).cloned().unwrap();
    (state, ready)
}

fn abilities(ready: &Ready, channel: u64) -> Abilities {
    ready
        .channels
        .iter()
        .find(|shown| shown.id == ChannelId::new(channel))
        .map(|shown| shown.abilities)
        .unwrap()
}

#[test]
fn channel_abilities_follow_permissions() {
    let deny_send = json!([{"id": "10", "type": 0, "allow": "0", "deny": SEND.to_string()}]);
    let cases = [
        (
            "everyone may send",
            VIEW | SEND | READ,
            json!([]),
            member(&[]),
            true,
            true,
        ),
        (
            "everyone overwrite denies",
            VIEW | SEND | READ,
            deny_send.clone(),
            member(&[]),
            true,
            false,
        ),
        (
            "role overwrite allows again",
            VIEW | SEND | READ,
            json!([
                {"id": "10", "type": 0, "allow": "0", "deny": SEND.to_string()},
                {"id": "11", "type": 0, "allow": SEND.to_string(), "deny": "0"}
            ]),
            member(&["11"]),
            true,
            true,
        ),
        (
            "member overwrite hides",
            VIEW | SEND | READ,
            json!([{"id": "100", "type": 1, "allow": "0", "deny": VIEW.to_string()}]),
            member(&[]),
            false,
            false,
        ),
        (
            "timeout keeps reading only",
            VIEW | SEND | READ,
            json!([]),
            json!({"user": {"id": "100"}, "roles": [],
                   "communication_disabled_until": "2023-11-14T22:14:20+00:00"}),
            true,
            false,
        ),
        (
            "past timeout is lifted",
            VIEW | SEND | READ,
            json!([]),
            json!({"user": {"id": "100"}, "roles": [],
                   "communication_disabled_until": "2023-11-14T22:13:19+00:00"}),
            true,
            true,
        ),
        (
            "administrator ignores overwrites",
            ADMINISTRATOR,
            deny_send,
            member(&[]),
            true,
            true,
        ),
    ];
    for (name, everyone, overwrites, mine, view, send) in cases {
        let (_, ready) = signed_in(&guild(everyone, overwrites, mine));
        let channel = abilities(&ready, 20);
        assert_eq!(channel.contains(Abilities::VIEW), view, "{name}");
        assert_eq!(channel.contains(Abilities::SEND), send, "{name}");
    }
    let (_, ready) = signed_in(&guild(VIEW, json!([]), member(&[])));
    assert!(abilities(&ready, 30).contains(Abilities::SEND));
}
