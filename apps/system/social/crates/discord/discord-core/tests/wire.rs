use discord_core::{ChannelId, InviteCode};
use rikka_test_property::{Source, check};

const CODE_CHARACTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-";
const SCHEMES: [&str; 3] = ["", "https://", "http://"];
const SUBDOMAINS: [&str; 4] = ["", "www.", "ptb.", "canary."];
const HOSTS: [&str; 4] = [
    "",
    "discord.gg/",
    "discord.com/invite/",
    "discordapp.com/invite/",
];
const TAILS: [&str; 5] = ["", "/", "?event=1", "#top", "/?with_counts=true"];
const PADDING: [&str; 3] = ["", " ", "\t "];
const FOREIGN: [char; 6] = ['@', '/', '%', 'é', ' ', '!'];
const LONGEST_CODE: usize = 64;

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

#[derive(Debug)]
struct Link {
    code: String,
    scheme: &'static str,
    subdomain: &'static str,
    host: &'static str,
    tail: &'static str,
    padding: &'static str,
    shouting: Vec<bool>,
}

impl Link {
    fn with_code(&self, code: &str) -> String {
        let prefix: String = match self.host {
            "" => String::new(),
            host => format!("{}{}{host}", self.scheme, self.subdomain),
        }
        .chars()
        .zip(self.shouting.iter().chain(std::iter::repeat(&false)))
        .map(|(character, &shout)| match shout {
            true => character.to_ascii_uppercase(),
            false => character,
        })
        .collect();
        format!("{0}{prefix}{code}{1}{0}", self.padding, self.tail)
    }
}

fn code(source: &mut Source) -> String {
    source
        .vec(1..=32, |source| char::from(source.pick(CODE_CHARACTERS)))
        .into_iter()
        .collect()
}

fn link(source: &mut Source) -> Link {
    Link {
        code: code(source),
        scheme: source.pick(&SCHEMES),
        subdomain: source.pick(&SUBDOMAINS),
        host: source.pick(&HOSTS),
        tail: source.pick(&TAILS),
        padding: source.pick(&PADDING),
        shouting: source.vec(0..=24, Source::bool),
    }
}

#[test]
fn invite_links_of_every_form_give_back_their_code() {
    check(link, |link| {
        let text = link.with_code(&link.code);
        let parsed = InviteCode::parse(&text);
        assert_eq!(
            parsed.as_ref().map(InviteCode::as_str),
            Some(link.code.as_str()),
            "{text:?}"
        );
    });
}

#[test]
fn invite_links_with_a_broken_code_give_nothing() {
    let broken = |source: &mut Source| {
        let link = link(source);
        let code = match source.bool() {
            true => {
                let at = 1 + source.below(link.code.len().max(2) - 1);
                let mut code = link.code.clone();
                code.insert(at.min(code.len()), source.pick(&FOREIGN));
                code.push(source.pick(CODE_CHARACTERS).into());
                code
            }
            false => link.code.repeat(LONGEST_CODE / link.code.len() + 1),
        };
        (link, code)
    };
    check(broken, |(link, code)| {
        let text = link.with_code(&code);
        assert_eq!(InviteCode::parse(&text), None, "{text:?}");
    });
}
