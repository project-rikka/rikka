use std::fmt::Write as _;

use crate::error::{Error, Result};

const SCHEMES: [&str; 3] = ["https", "http", "mailto"];

const ESCAPED: [char; 6] = [' ', '"', '<', '>', '\\', '`'];

/// A link taken from content other people write, such as messages, pages and notifications.
///
/// Only `https`, `http` and `mailto` links exist as this type, so following one can start a
/// browser or a mail composer but never opens a file, a share or another program's scheme.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Link(String);

impl Link {
    /// Reads `text` as a link, refusing every other scheme, plain paths and control characters.
    pub fn parse(text: &str) -> Result<Link> {
        let text = text.trim();
        let refused = || Error::RefusedLink {
            link: text.escape_debug().to_string(),
        };
        let (scheme, rest) = text.split_once(':').ok_or_else(refused)?;
        let is_known = SCHEMES
            .iter()
            .any(|known| scheme.eq_ignore_ascii_case(known));
        if !is_known || rest.is_empty() || text.contains(char::is_control) {
            return Err(refused());
        }
        let is_mail = scheme.eq_ignore_ascii_case("mailto");
        if !is_mail && !rest.starts_with("//") {
            return Err(refused());
        }
        Ok(Link(escaped(text)))
    }

    /// The link's address, with quotes, spaces and backslashes percent-encoded.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Opens the link in the person's browser or mail composer.
    pub fn open(&self) -> Result<()> {
        crate::open(&self.0)
    }
}

/// Opens a link taken from content other people write; see [`Link`].
pub fn open_link(text: &str) -> Result<()> {
    Link::parse(text)?.open()
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match ESCAPED.contains(&character) {
            true => {
                let _ = write!(out, "%{:02X}", u32::from(character));
            }
            false => out.push(character),
        }
    }
    out
}
