use crate::{ChannelId, InviteCode, SpaceId, UserId};

const SCHEMES: [&str; 2] = ["https://", "http://"];
const SUBDOMAINS: [&str; 3] = ["www.", "ptb.", "canary."];
const INVITES: [&str; 3] = [
    "discord.gg/",
    "discord.com/invite/",
    "discordapp.com/invite/",
];
const CHANNELS: [&str; 2] = ["discord.com/channels/", "discordapp.com/channels/"];
const USERS: [&str; 2] = ["discord.com/users/", "discordapp.com/users/"];
const HOME: &str = "@me";
const ORIGIN: &str = "https://discord.com/channels";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Link {
    Home,
    Direct(ChannelId),
    Space(SpaceId),
    Channel { space: SpaceId, channel: ChannelId },
    Invite(InviteCode),
    User(UserId),
}

impl Link {
    #[must_use]
    pub fn parse(input: &str) -> Option<Link> {
        let rest = strip_any(input.trim(), &SCHEMES)?;
        let rest = strip_any(rest, &SUBDOMAINS).unwrap_or(rest);
        if strip_any(rest, &INVITES).is_some() {
            return InviteCode::parse(input).map(Link::Invite);
        }
        let id = |text: &str| text.parse::<u64>().ok();
        if let Some(user) = strip_any(rest, &USERS) {
            let user = user.split(['/', '?', '#']).next()?;
            return Some(Link::User(id(user)?.into()));
        }
        let path = strip_any(rest, &CHANNELS)?.split(['?', '#']).next()?;
        let mut segments = path.split('/').filter(|segment| !segment.is_empty());
        let scope = segments.next()?;
        let channel = segments.next();
        match (scope, channel) {
            (HOME, None) => Some(Link::Home),
            (HOME, Some(channel)) => Some(Link::Direct(id(channel)?.into())),
            (space, None) => Some(Link::Space(id(space)?.into())),
            (space, Some(channel)) => Some(Link::Channel {
                space: id(space)?.into(),
                channel: id(channel)?.into(),
            }),
        }
    }

    #[must_use]
    pub fn url(&self) -> String {
        match self {
            Link::Home => format!("{ORIGIN}/{HOME}"),
            Link::Direct(channel) => format!("{ORIGIN}/{HOME}/{}", channel.get()),
            Link::Space(space) => format!("{ORIGIN}/{}", space.get()),
            Link::Channel { space, channel } => {
                format!("{ORIGIN}/{}/{}", space.get(), channel.get())
            }
            Link::Invite(code) => format!("https://discord.gg/{code}"),
            Link::User(user) => format!("https://discord.com/users/{}", user.get()),
        }
    }
}

fn strip_any<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes.iter().find_map(|prefix| {
        let head = text.get(..prefix.len())?;
        head.eq_ignore_ascii_case(prefix)
            .then(|| &text[prefix.len()..])
    })
}
