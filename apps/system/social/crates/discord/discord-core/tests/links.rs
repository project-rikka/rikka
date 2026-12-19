use discord_core::{ChannelId, InviteCode, Link, SpaceId, UserId};

#[test]
fn discord_addresses_become_links() {
    let invite = |code: &str| InviteCode::parse(code).map(Link::Invite);
    let cases = [
        ("https://discord.com/channels/@me", Some(Link::Home)),
        (
            "https://discord.com/channels/@me/42",
            Some(Link::Direct(ChannelId::new(42))),
        ),
        (
            "https://ptb.discord.com/channels/7",
            Some(Link::Space(SpaceId::new(7))),
        ),
        (
            "https://discordapp.com/channels/7/42/99?x=1",
            Some(Link::Channel {
                space: SpaceId::new(7),
                channel: ChannelId::new(42),
            }),
        ),
        (
            "https://discord.com/users/5/",
            Some(Link::User(UserId::new(5))),
        ),
        ("https://discord.com/users/someone", None),
        ("https://discord.gg/rikka", invite("rikka")),
        ("https://discord.com/invite/rikka", invite("rikka")),
        ("https://discord.com/channels/me/42", None),
        ("https://discord.com/app", None),
        ("rikka", None),
        ("https://x.com/rikka", None),
    ];
    for (url, expected) in cases {
        assert_eq!(Link::parse(url), expected, "{url}");
    }
}

#[test]
fn links_round_trip_through_their_address() {
    let links = [
        Link::Home,
        Link::Direct(ChannelId::new(42)),
        Link::Space(SpaceId::new(7)),
        Link::Channel {
            space: SpaceId::new(7),
            channel: ChannelId::new(42),
        },
        Link::User(UserId::new(5)),
    ];
    for link in links {
        assert_eq!(Link::parse(&link.url()), Some(link.clone()), "{link:?}");
    }
}
