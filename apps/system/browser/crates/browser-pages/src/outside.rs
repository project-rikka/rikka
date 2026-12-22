use url::Url;

use crate::route::SCHEME;

const INSIDE_ONLY: [&str; 13] = [
    "about",
    "blob",
    "chrome",
    "data",
    "file",
    "filesystem",
    "jar",
    "javascript",
    "moz-extension",
    "resource",
    "vbscript",
    "view-source",
    SCHEME,
];
const LONGEST_SHOWN: usize = 120;

/// An address a page may hand to another app, which happens only once the person agrees to it.
///
/// Files, plain paths and the addresses that mean something only inside a browser are refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutsideAddress(Url);

impl OutsideAddress {
    #[must_use]
    pub fn parse(uri: &str) -> Option<OutsideAddress> {
        let url = Url::parse(uri).ok()?;
        (!INSIDE_ONLY.contains(&url.scheme())).then_some(OutsideAddress(url))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// The address with its scheme, cut to a length a person can read before agreeing.
    #[must_use]
    pub fn shown(&self) -> String {
        let whole = self.as_str();
        match whole.char_indices().nth(LONGEST_SHOWN) {
            Some((end, _)) => format!("{}…", &whole[..end]),
            None => whole.to_owned(),
        }
    }
}
