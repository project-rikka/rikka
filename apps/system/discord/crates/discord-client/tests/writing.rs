use discord_client::writing::{emoji, message_link};
use discord_core::{
    Abilities, Channel, ChannelId, ChannelKind, ChannelNotify, Emoji, EmojiId, MessageId,
    Permissions, Picture, SpaceId,
};

fn channel(space: Option<u64>) -> Channel {
    Channel {
        id: ChannelId::new(20),
        space: space.map(SpaceId::new),
        kind: ChannelKind::Text,
        name: String::new(),
        topic: None,
        parent: None,
        position: 0,
        icon: None,
        recipients: Vec::new(),
        abilities: Abilities::ALL,
        permissions: Permissions::ALL,
        nsfw: false,
        muted: false,
        notify: ChannelNotify::default(),
        slowmode: 0,
        last_activity: None,
        thread: None,
        forum: None,
        bitrate: None,
        user_limit: None,
    }
}

#[test]
fn custom_emoji_keep_id_and_animation() {
    let still = Emoji {
        id: Some(EmojiId::new(9)),
        name: "wave".into(),
        picture: Some(Picture::fixed("https://cdn/9.webp")),
    };
    let moving = Emoji {
        picture: Some(Picture::fixed("https://cdn/9.webp").animated(true)),
        ..still.clone()
    };

    assert_eq!(emoji(&still), "<:wave:9>");
    assert_eq!(emoji(&moving), "<a:wave:9>");
    assert_eq!(emoji(&Emoji::unicode("👍")), "👍");
}

#[test]
fn message_link_names_guild_or_me() {
    assert_eq!(
        message_link(&channel(Some(10)), &MessageId::new(30)),
        "https://discord.com/channels/10/20/30"
    );
    assert_eq!(
        message_link(&channel(None), &MessageId::new(30)),
        "https://discord.com/channels/@me/20/30"
    );
}
