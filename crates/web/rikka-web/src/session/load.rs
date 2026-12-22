use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use rikka_engine_protocol::messages::Navigate;
use rikka_engine_protocol::messages::navigate::Header;

const UNRESERVED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

#[must_use]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Load {
    uri: String,
    headers: Vec<(String, String)>,
    referrer: Option<String>,
}

impl Load {
    pub fn uri(uri: impl Into<String>) -> Load {
        Load {
            uri: uri.into(),
            ..Load::default()
        }
    }

    pub fn html(document: impl AsRef<str>) -> Load {
        Load::uri(format!(
            "data:text/html;charset=utf-8,{}",
            utf8_percent_encode(document.as_ref(), UNRESERVED)
        ))
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Load {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn referrer(mut self, uri: impl Into<String>) -> Load {
        self.referrer = Some(uri.into());
        self
    }

    pub(crate) fn wire(self, tab: i32) -> Navigate {
        Navigate {
            tab,
            url: self.uri,
            link: self.referrer.is_some(),
            referrer: self.referrer.unwrap_or_default(),
            headers: self
                .headers
                .into_iter()
                .map(|(name, value)| Header { name, value })
                .collect(),
        }
    }
}

impl From<&str> for Load {
    fn from(uri: &str) -> Load {
        Load::uri(uri)
    }
}

impl From<String> for Load {
    fn from(uri: String) -> Load {
        Load::uri(uri)
    }
}
