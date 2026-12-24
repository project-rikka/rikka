use percent_encoding::{NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use twitter_core::{ListId, TweetId};

const ORIGIN: &str = "https://x.com";
const SCHEMES: [&str; 2] = ["https://", "http://"];
const HOSTS: [&str; 4] = ["x.com", "twitter.com", "mobile.twitter.com", "mobile.x.com"];
const RESERVED: [&str; 10] = [
    "i",
    "home",
    "explore",
    "search",
    "notifications",
    "messages",
    "settings",
    "intent",
    "compose",
    "hashtag",
];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Address {
    Home,
    Explore,
    Search(String),
    Notifications,
    Messages,
    Chat(String),
    Bookmarks,
    List(ListId),
    Status(TweetId),
    Profile(String),
    Lists(String),
    Post(String),
}

impl Address {
    #[must_use]
    pub fn parse(input: &str) -> Option<Address> {
        let input = input.trim();
        let rest = SCHEMES.iter().find_map(|scheme| {
            input
                .get(..scheme.len())
                .filter(|head| head.eq_ignore_ascii_case(scheme))
                .map(|_| &input[scheme.len()..])
        })?;
        let (authority, rest) = rest.split_once('/').unwrap_or((rest, ""));
        let host = authority.to_ascii_lowercase();
        let host = host.trim_start_matches("www.");
        if !HOSTS.contains(&host) {
            return None;
        }
        let rest = rest.split('#').next().unwrap_or_default();
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let param = |key: &str| {
            query.split('&').find_map(|pair| {
                let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                (name == key).then(|| decode(value))
            })
        };
        let segments: Vec<&str> = path
            .split('/')
            .filter(|segment| !segment.is_empty())
            .collect();
        let id = |text: &str| text.parse::<u64>().ok();
        Some(match segments.as_slice() {
            [] | ["home"] => Address::Home,
            ["explore", ..] => Address::Explore,
            ["search"] => Address::Search(param("q")?),
            ["hashtag", tag] => Address::Search(format!("#{}", decode(tag))),
            ["notifications", ..] => Address::Notifications,
            ["messages"] => Address::Messages,
            ["messages", "compose"] => Address::Messages,
            ["messages", conversation] => Address::Chat(decode(conversation)),
            ["i", "bookmarks"] => Address::Bookmarks,
            ["i", "lists", list, ..] => Address::List(ListId::new(id(list)?)),
            ["i", "status", tweet, ..] | ["i", "web", "status", tweet, ..] => {
                Address::Status(TweetId::new(id(tweet)?))
            }
            ["intent", "post" | "tweet"] | ["compose", "post" | "tweet"] => {
                let text: Vec<String> = [param("text"), param("url")]
                    .into_iter()
                    .flatten()
                    .collect();
                Address::Post(text.join(" "))
            }
            [handle, "status", tweet, ..] if is_handle(handle) => {
                Address::Status(TweetId::new(id(tweet)?))
            }
            [handle, "lists"] if is_handle(handle) => Address::Lists((*handle).to_owned()),
            [handle] if is_handle(handle) => Address::Profile((*handle).to_owned()),
            _ => return None,
        })
    }

    #[must_use]
    pub fn url(&self) -> String {
        match self {
            Address::Home => format!("{ORIGIN}/home"),
            Address::Explore => format!("{ORIGIN}/explore"),
            Address::Search(query) => format!("{ORIGIN}/search?q={}", encode(query)),
            Address::Notifications => format!("{ORIGIN}/notifications"),
            Address::Messages => format!("{ORIGIN}/messages"),
            Address::Chat(conversation) => format!("{ORIGIN}/messages/{}", encode(conversation)),
            Address::Bookmarks => format!("{ORIGIN}/i/bookmarks"),
            Address::List(list) => format!("{ORIGIN}/i/lists/{}", list.get()),
            Address::Status(tweet) => format!("{ORIGIN}/i/status/{}", tweet.get()),
            Address::Profile(handle) => format!("{ORIGIN}/{handle}"),
            Address::Lists(handle) => format!("{ORIGIN}/{handle}/lists"),
            Address::Post(text) => format!("{ORIGIN}/intent/post?text={}", encode(text)),
        }
    }
}

fn is_handle(text: &str) -> bool {
    text.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        && !RESERVED.contains(&text)
}

fn decode(text: &str) -> String {
    percent_decode_str(&text.replace('+', " "))
        .decode_utf8_lossy()
        .into_owned()
}

fn encode(text: &str) -> String {
    utf8_percent_encode(text, NON_ALPHANUMERIC).to_string()
}
