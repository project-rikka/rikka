use url::Url;

use crate::model::PostId;

pub const ORIGIN: &str = "https://www.fanbox.cc";
const ROOT_HOST: &str = "fanbox.cc";
const WEB_HOST: &str = "www.fanbox.cc";
const RESERVED_HOSTS: [&str; 4] = ["www", "api", "downloads", "help"];
const SEARCH_QUERY: &str = "q";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Address {
    Home,
    Supporting,
    Creators,
    Discover,
    Search(String),
    Notifications,
    Creator(String),
    Plans(String),
    Post { creator: Option<String>, id: PostId },
}

impl Address {
    #[must_use]
    pub fn parse(text: &str) -> Option<Address> {
        let url = Url::parse(text.trim()).ok()?;
        if !matches!(url.scheme(), "http" | "https") {
            return None;
        }
        let host = url.host_str()?;
        let parts: Vec<&str> = url
            .path_segments()
            .map(|parts| parts.filter(|part| !part.is_empty()).collect())
            .unwrap_or_default();
        if host == WEB_HOST || host == ROOT_HOST {
            let query = url
                .query_pairs()
                .find(|(name, _)| name == SEARCH_QUERY)
                .map(|(_, value)| value.trim().to_owned())
                .filter(|value| !value.is_empty());
            return web(&parts, query);
        }
        let creator = host.strip_suffix(ROOT_HOST)?.strip_suffix('.')?;
        if creator.is_empty() || creator.contains('.') || RESERVED_HOSTS.contains(&creator) {
            return None;
        }
        creator_page(creator, &parts)
    }

    #[must_use]
    pub fn url(&self) -> String {
        match self {
            Address::Home => format!("{ORIGIN}/home"),
            Address::Supporting => format!("{ORIGIN}/home/supporting"),
            Address::Creators => format!("{ORIGIN}/creators/following"),
            Address::Discover => format!("{ORIGIN}/creators/find"),
            Address::Search(query) => {
                let mut url = Url::parse(&format!("{ORIGIN}/creators/find"))
                    .expect("the FANBOX search address is valid");
                url.query_pairs_mut().append_pair(SEARCH_QUERY, query);
                url.into()
            }
            Address::Notifications => format!("{ORIGIN}/notifications"),
            Address::Creator(creator) => format!("{ORIGIN}/@{creator}"),
            Address::Plans(creator) => format!("{ORIGIN}/@{creator}/plans"),
            Address::Post {
                creator: Some(creator),
                id,
            } => format!("{ORIGIN}/@{creator}/posts/{id}"),
            Address::Post { creator: None, id } => format!("{ORIGIN}/posts/{id}"),
        }
    }
}

fn web(parts: &[&str], query: Option<String>) -> Option<Address> {
    Some(match parts {
        [] | ["home"] => Address::Home,
        ["home", "supporting"] => Address::Supporting,
        ["creators", "following" | "supporting"] => Address::Creators,
        ["creators", "find", ..] => match query {
            Some(query) => Address::Search(query),
            None => Address::Discover,
        },
        ["notifications"] => Address::Notifications,
        ["posts", id] => Address::Post {
            creator: None,
            id: post_id(id)?,
        },
        [handle, rest @ ..] => {
            let creator = handle.strip_prefix('@')?;
            if creator.is_empty() {
                return None;
            }
            creator_page(creator, rest)?
        }
    })
}

fn creator_page(creator: &str, parts: &[&str]) -> Option<Address> {
    let creator = creator.to_owned();
    Some(match parts {
        [] | ["posts"] => Address::Creator(creator),
        ["plans"] => Address::Plans(creator),
        ["posts", id] => Address::Post {
            creator: Some(creator),
            id: post_id(id)?,
        },
        _ => return None,
    })
}

fn post_id(text: &str) -> Option<PostId> {
    text.chars()
        .all(|character| character.is_ascii_digit())
        .then(|| PostId(text.to_owned()))
        .filter(|id| !id.0.is_empty())
}
