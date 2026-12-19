use discord_wire::{Channel, Message, Ready, snowflake};

#[test]
fn snowflakes_decode_discord_epoch() {
    assert_eq!(
        snowflake::millis("175928847299117063"),
        Some(1_462_015_105_796)
    );
    assert_eq!(snowflake::millis("not a number"), None);
    assert_eq!(snowflake::value("x"), 0);
    assert!(snowflake::newer("175928847299117064", "175928847299117063"));
}

#[test]
fn tolerant_fields_accept_discord_variants() {
    let message: Message = serde_json::from_str(
        r#"{
            "id": "10",
            "channel_id": "20",
            "type": 0,
            "content": "hi",
            "nonce": 1234,
            "mentions": [{"id": "1", "username": "a"}, {"id": 5}],
            "mention_roles": null,
            "pinned": null,
            "attachments": []
        }"#,
    )
    .unwrap();
    assert_eq!(message.nonce.as_deref(), Some("1234"));
    assert_eq!(message.mentions.len(), 1);
    assert!(message.mention_roles.is_empty());
    assert!(!message.pinned);

    let channel: Channel = serde_json::from_str(
        r#"{
            "id": "30",
            "type": 0,
            "last_message_id": 0,
            "applied_tags": [7, "8"],
            "permission_overwrites": [
                {"id": "1", "type": "member", "allow": "1024", "deny": 0},
                {"id": "2", "type": 0, "allow": 8, "deny": "2048"}
            ]
        }"#,
    )
    .unwrap();
    assert_eq!(channel.last_message_id, None);
    assert_eq!(channel.applied_tags, ["7", "8"]);
    let overwrites: Vec<(bool, u64, u64)> = channel
        .permission_overwrites
        .iter()
        .map(|overwrite| (overwrite.is_member(), overwrite.allow, overwrite.deny))
        .collect();
    assert_eq!(overwrites, [(true, 1024, 0), (false, 8, 2048)]);
}

#[test]
fn ready_reads_listed_and_plain_states() {
    let ready: Ready = serde_json::from_str(
        r#"{
            "user": {"id": "1", "username": "me"},
            "session_id": "abc",
            "read_state": {"entries": [{"id": "20", "last_message_id": "5"}], "partial": false},
            "user_guild_settings": [{"guild_id": "10"}]
        }"#,
    )
    .unwrap();
    assert_eq!(ready.read_state.len(), 1);
    assert_eq!(ready.user_guild_settings.len(), 1);
    assert_eq!(ready.session_id, "abc");
}
