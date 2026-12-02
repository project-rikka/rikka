use discord_core::ChannelId;

#[test]
fn snowflakes_serialize_as_strings() {
    let id = ChannelId::new(81_384_788_765_712_384);
    let json = serde_json::to_string(&id).unwrap();
    assert_eq!(json, "\"81384788765712384\"");
    assert_eq!(serde_json::from_str::<ChannelId>(&json).unwrap(), id);
    assert_eq!(
        serde_json::from_str::<ChannelId>("81384788765712384").unwrap(),
        id
    );
}
