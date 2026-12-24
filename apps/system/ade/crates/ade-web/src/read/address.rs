use rikka_net::Url;

use crate::error::{Error, Result};

const GITHUB: &str = "github.com";
const GITHUB_RAW: &str = "raw.githubusercontent.com";
const GITLAB_VIEW: &str = "/-/blob/";
const GITLAB_RAW: &str = "/-/raw/";

pub(super) fn parse(address: &str) -> Result<Url> {
    let refused = || Error::Address(address.to_owned());
    let mut url = Url::parse(address.trim()).map_err(|_| refused())?;
    if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
        return Err(refused());
    }
    url.set_fragment(None);
    Ok(source_file(&url).unwrap_or(url))
}

fn source_file(url: &Url) -> Option<Url> {
    let path = url.path();
    if url.host_str() == Some(GITHUB) {
        let mut parts = path.trim_start_matches('/').splitn(4, '/');
        let (owner, repository, view, file) =
            (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        if view != "blob" {
            return None;
        }
        return Url::parse(&format!("https://{GITHUB_RAW}/{owner}/{repository}/{file}")).ok();
    }
    if path.contains(GITLAB_VIEW) {
        let mut raw = url.clone();
        raw.set_path(&path.replacen(GITLAB_VIEW, GITLAB_RAW, 1));
        return Some(raw);
    }
    None
}
