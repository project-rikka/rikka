use std::net::SocketAddr;

use percent_encoding::percent_decode_str;

use crate::head::{Fault, Head};

/// The address of a request with all that clients may write in several ways
/// written in one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    /// The host without its port.
    pub host: String,
    pub port: u16,
    pub path: String,
    /// The query with its question mark, or nothing.
    pub query: String,
}

fn split_port(authority: &str) -> (&str, Option<u16>) {
    let end_of_address = authority.rfind(']').map_or(0, |at| at + 1);
    match authority[end_of_address..].rfind(':') {
        Some(at) => {
            let at = end_of_address + at;
            (&authority[..at], authority[at + 1..].parse().ok())
        }
        None => (authority, None),
    }
}

fn unescaped(path: &str) -> String {
    String::from_utf8(percent_decode_str(path).collect())
        .unwrap_or_else(|error| error.into_bytes().into_iter().map(char::from).collect())
}

fn without_dots(path: &str) -> String {
    let path = path.replace('\\', "/");
    let mut kept: Vec<&str> = Vec::new();
    let mut segments = path.split('/').skip(1).peekable();
    while let Some(segment) = segments.next() {
        let is_last = segments.peek().is_none();
        match segment {
            "." | ".." => {
                if segment == ".." {
                    kept.pop();
                }
                if is_last {
                    kept.push("");
                }
            }
            segment => kept.push(segment),
        }
    }
    format!("/{}", kept.join("/"))
}

impl Url {
    /// The address `head` asks for of a server at `local`.
    ///
    /// # Errors
    ///
    /// Fails for what is no address.
    pub fn of(head: &Head, local: SocketAddr) -> Result<Self, Fault> {
        let target = str::from_utf8(&head.target).map_err(|_| Fault::Malformed)?;
        let absolute = target
            .split_once("://")
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("http"));
        let (authority, rest) = match absolute {
            Some((_, rest)) => {
                let end = rest.find(['/', '?']).unwrap_or(rest.len());
                (Some(&rest[..end]), &rest[end..])
            }
            None => (None, target),
        };
        let host = head.values("Host").next().unwrap_or_default();
        let host = str::from_utf8(host).map_err(|_| Fault::Malformed)?;
        let (host, port) = split_port(authority.unwrap_or(host));
        let (path, query) = match rest.find('?') {
            Some(at) => rest.split_at(at),
            None => (rest, ""),
        };
        let path = match path {
            "" | "*" => "/",
            path if path.starts_with('/') => path,
            _ => return Err(Fault::Malformed),
        };
        let host = match (host, local) {
            ("", SocketAddr::V4(local)) => local.ip().to_string(),
            ("", SocketAddr::V6(local)) => format!("[{}]", local.ip()),
            (host, _) => host.to_ascii_lowercase(),
        };
        Ok(Self {
            host,
            port: port.unwrap_or(local.port()),
            path: without_dots(&unescaped(path)),
            query: query.to_owned(),
        })
    }
}
