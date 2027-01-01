use std::net::{IpAddr, Ipv6Addr};

use crate::url::Url;

/// The hosts a program listens for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    /// Every host, before all others: `+`.
    All,
    Named(String),
    Address(IpAddr),
    /// Every host nobody else listens for: `*`.
    Others,
}

/// An address programs listen at with all below it, as in
/// `http://+:8080/files/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefix {
    pub is_secure: bool,
    pub host: Host,
    pub port: u16,
    path: String,
}

/// How well a prefix fits an address; the greatest one gets the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rank {
    host: u8,
    path: usize,
}

fn address_of(host: &str) -> Option<IpAddr> {
    let bare = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'));
    match bare {
        Some(bare) => bare.parse::<Ipv6Addr>().ok().map(IpAddr::V6),
        None => host.parse().ok(),
    }
}

impl Prefix {
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (scheme, rest) = text.split_once("://")?;
        let is_secure = match scheme.to_ascii_lowercase().as_str() {
            "http" => false,
            "https" => true,
            _ => return None,
        };
        let (authority, path) = rest.split_at(rest.find('/')?);
        let end_of_address = authority.rfind(']').map_or(0, |at| at + 1);
        let (host, port) = match authority[end_of_address..].rfind(':') {
            Some(at) => {
                let at = end_of_address + at;
                (&authority[..at], authority[at + 1..].parse().ok()?)
            }
            None => (authority, if is_secure { 443 } else { 80 }),
        };
        let host = match host {
            "" => return None,
            "+" => Host::All,
            "*" => Host::Others,
            host => match address_of(host) {
                Some(address) => Host::Address(address),
                None => Host::Named(host.to_lowercase()),
            },
        };
        let mut path = path.to_lowercase();
        if !path.ends_with('/') {
            path.push('/');
        }
        Some(Self {
            is_secure,
            host,
            port,
            path,
        })
    }

    /// Whether only programs of the same machine reach it.
    #[must_use]
    pub fn is_local(&self) -> bool {
        match &self.host {
            Host::Named(name) => name == "localhost",
            Host::Address(address) => address.is_loopback(),
            Host::All | Host::Others => false,
        }
    }

    /// How well it fits a request that arrived at the port `arrived_at`.
    #[must_use]
    pub fn rank(&self, url: &Url, arrived_at: u16) -> Option<Rank> {
        if self.port != arrived_at {
            return None;
        }
        let host = match &self.host {
            Host::All => 3,
            Host::Named(name) if *name == url.host => 2,
            Host::Address(address) if address_of(&url.host) == Some(*address) => 2,
            Host::Others => 0,
            Host::Named(_) | Host::Address(_) => return None,
        };
        let mut path = url.path.to_lowercase();
        path.push('/');
        path.starts_with(&self.path).then_some(Rank {
            host,
            path: self.path.len(),
        })
    }
}
