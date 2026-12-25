use rikka_encoding::{Decoder, Encoding};
use rikka_net::Url;
use rikka_tool::Picture;

const PDF_MARK: &[u8] = b"%PDF-";
const PDF_MARK_WITHIN: usize = 1024;
const CHARSET_WITHIN: usize = 4096;
const LONGEST_EXTENSION: usize = 8;

const TEXT_MEDIA: [(&str, &str); 12] = [
    ("application/json", "json"),
    ("application/javascript", "js"),
    ("application/x-javascript", "js"),
    ("application/xml", "xml"),
    ("application/yaml", "yaml"),
    ("application/x-yaml", "yaml"),
    ("application/toml", "toml"),
    ("application/x-sh", "sh"),
    ("application/sql", "sql"),
    ("text/css", "css"),
    ("text/csv", "csv"),
    ("image/svg+xml", "svg"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Html,
    Markdown,
    Pdf,
    Picture(&'static str),
    Text(String),
    Other(String),
}

#[derive(Clone, Debug)]
pub(super) struct Served {
    media: String,
    charset: Option<&'static Encoding>,
}

impl Served {
    pub(super) fn new(content_type: Option<&str>) -> Served {
        let mut parts = content_type.unwrap_or_default().split(';');
        let media = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
        let charset = parts.find_map(|parameter| {
            let (name, value) = parameter.split_once('=')?;
            name.trim()
                .eq_ignore_ascii_case("charset")
                .then(|| Encoding::for_label(value.trim().trim_matches('"').as_bytes()))
                .flatten()
        });
        Served { media, charset }
    }

    pub(super) fn media(&self) -> &str {
        &self.media
    }

    pub(super) fn kind(&self, address: &Url, body: &[u8]) -> Kind {
        if body[..body.len().min(PDF_MARK_WITHIN)]
            .windows(PDF_MARK.len())
            .any(|window| window == PDF_MARK)
        {
            return Kind::Pdf;
        }
        if let Some(picture) = Picture::sniff(body) {
            return Kind::Picture(picture.media.extension());
        }
        match self.media.as_str() {
            "text/html" | "application/xhtml+xml" => return Kind::Html,
            "text/markdown" | "text/x-markdown" => return Kind::Markdown,
            _ => {}
        }
        let named = extension(address);
        if self.is_text() || (self.is_unnamed() && is_readable(body)) {
            return match named.as_deref() {
                _ if self.is_unnamed() && begins_as_html(body) => Kind::Html,
                Some("md" | "markdown") => Kind::Markdown,
                _ => Kind::Text(
                    named
                        .or_else(|| self.known_extension())
                        .unwrap_or_else(|| "txt".to_owned()),
                ),
            };
        }
        Kind::Other(named.unwrap_or_else(|| "bin".to_owned()))
    }

    pub(super) fn decode(&self, address: &Url, body: &[u8], kind: &Kind) -> String {
        let stated = self.charset.or_else(|| match kind {
            Kind::Html => stated_charset(body),
            _ => None,
        });
        Decoder::new()
            .declared(stated)
            .top_level_domain(address.host_str().and_then(|host| host.rsplit('.').next()))
            .decode(body)
            .text
    }

    fn is_text(&self) -> bool {
        self.media.starts_with("text/")
            || self.media.ends_with("+json")
            || self.media.ends_with("+xml")
            || self.known_extension().is_some()
    }

    fn is_unnamed(&self) -> bool {
        matches!(
            self.media.as_str(),
            "" | "application/octet-stream" | "binary/octet-stream"
        )
    }

    fn known_extension(&self) -> Option<String> {
        TEXT_MEDIA
            .iter()
            .find(|(media, _)| *media == self.media)
            .map(|(_, extension)| (*extension).to_owned())
    }
}

fn extension(address: &Url) -> Option<String> {
    let name = address.path_segments()?.next_back()?;
    let (stem, extension) = name.rsplit_once('.')?;
    let is_plain = !stem.is_empty()
        && (1..=LONGEST_EXTENSION).contains(&extension.len())
        && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
        && !extension.bytes().all(|byte| byte.is_ascii_digit());
    is_plain.then(|| extension.to_ascii_lowercase())
}

fn is_readable(body: &[u8]) -> bool {
    !body.contains(&0) && std::str::from_utf8(body).is_ok()
}

fn begins_as_html(body: &[u8]) -> bool {
    let start = body.trim_ascii_start();
    ["<!doctype html", "<html"].iter().any(|mark| {
        start
            .get(..mark.len())
            .is_some_and(|begun| begun.eq_ignore_ascii_case(mark.as_bytes()))
    })
}

fn stated_charset(body: &[u8]) -> Option<&'static Encoding> {
    const STATED: &str = "charset=";
    let start = String::from_utf8_lossy(&body[..body.len().min(CHARSET_WITHIN)]);
    let lowered = start.to_ascii_lowercase();
    let at = lowered.find(STATED)? + STATED.len();
    let label: String = lowered[at..]
        .trim_start_matches(['"', '\''])
        .chars()
        .take_while(|character| character.is_ascii_alphanumeric() || "-_:".contains(*character))
        .collect();
    Encoding::for_label(label.as_bytes())
}
