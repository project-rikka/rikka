use std::collections::BTreeMap;

use rikka_net::{CancelToken, Client, HeaderMap, Url, header};

use crate::error::{Error, Result};
use crate::family::{Family, Forge, Source};
use crate::release::{self, Release};
use crate::store::Runner;
use crate::version::Version;

const GITHUB_API: &str = "https://api.github.com";

const GITHUB_ACCEPT: &str = "application/vnd.github+json";

const GITHUB_VERSION_HEADER: &str = "x-github-api-version";

const GITHUB_VERSION: &str = "2022-11-28";

const PAGE_SIZE: u32 = 30;

const LATEST_PAGES: u32 = 3;

const LISTING_LIMIT: usize = 16 << 20;

const CHECKSUM_LIMIT: usize = 1 << 20;

#[derive(Debug, Clone)]
pub struct Catalog {
    client: Client,
    github_api: Url,
    forgejo_origin: Option<Url>,
}

#[derive(Debug, Clone)]
pub struct ReleasePage {
    pub releases: Vec<Release>,
    pub next: Option<u32>,
}

#[derive(Debug)]
pub struct UpdateCheck {
    pub family: Family,
    pub installed: Version,
    pub update: Result<Option<Release>>,
}

impl Catalog {
    #[must_use]
    pub fn new() -> Catalog {
        Catalog {
            client: Client::new(),
            github_api: Url::parse(GITHUB_API).expect("the GitHub API address is valid"),
            forgejo_origin: None,
        }
    }

    #[must_use]
    pub fn with_github_api(mut self, api: Url) -> Catalog {
        self.github_api = api;
        self
    }

    #[must_use]
    pub fn with_forgejo_origin(mut self, origin: Url) -> Catalog {
        self.forgejo_origin = Some(origin);
        self
    }

    pub fn releases(&self, family: Family, page: u32) -> Result<ReleasePage> {
        let source = family.source();
        let url = self.listing_url(source, page);
        let mut request = self.client.blocking().get(url.as_str());
        if matches!(source.forge, Forge::GitHub { .. }) {
            request = request
                .header(header::ACCEPT, GITHUB_ACCEPT)
                .header(GITHUB_VERSION_HEADER, GITHUB_VERSION);
        }
        let response = request
            .send()
            .and_then(rikka_net::blocking::Response::error_for_status)
            .map_err(Error::fetch(&url))?;
        let next = has_next(response.headers()).then_some(page + 1);
        let body = response
            .bytes_limited(LISTING_LIMIT)
            .map_err(Error::fetch(&url))?;
        let releases = release::from_listing(source, &body)
            .map_err(|source| Error::Listing { url, source })?;
        Ok(ReleasePage { releases, next })
    }

    pub fn latest(&self, family: Family) -> Result<Option<Release>> {
        let mut page = 1;
        while page <= LATEST_PAGES {
            let listing = self.releases(family, page)?;
            if let Some(release) = listing
                .releases
                .into_iter()
                .find(|release| !release.prerelease)
            {
                return Ok(Some(release));
            }
            let Some(next) = listing.next else {
                break;
            };
            page = next;
        }
        Ok(None)
    }

    #[must_use]
    pub fn updates(&self, runners: &[Runner]) -> Vec<UpdateCheck> {
        let mut newest: BTreeMap<Family, Version> = BTreeMap::new();
        for identity in runners.iter().filter_map(|runner| runner.identity.as_ref()) {
            let entry = newest
                .entry(identity.family)
                .or_insert_with(|| identity.version.clone());
            if identity.version > *entry {
                *entry = identity.version.clone();
            }
        }
        newest
            .into_iter()
            .map(|(family, installed)| UpdateCheck {
                family,
                update: self
                    .latest(family)
                    .map(|latest| latest.filter(|release| release.version > installed)),
                installed,
            })
            .collect()
    }

    pub(crate) fn client(&self) -> &Client {
        &self.client
    }

    pub(crate) fn checksum_listing(&self, url: &Url, cancel: &CancelToken) -> Result<String> {
        let bytes = self
            .client
            .blocking()
            .get(url.as_str())
            .cancel_token(cancel.clone())
            .send()
            .and_then(rikka_net::blocking::Response::error_for_status)
            .and_then(|response| response.bytes_limited(CHECKSUM_LIMIT))
            .map_err(Error::fetch(url.as_str()))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn listing_url(&self, source: &Source, page: u32) -> String {
        match source.forge {
            Forge::GitHub { owner, repo } => format!(
                "{}/repos/{owner}/{repo}/releases?per_page={PAGE_SIZE}&page={page}",
                self.github_api.as_str().trim_end_matches('/'),
            ),
            Forge::Forgejo {
                origin,
                owner,
                repo,
            } => format!(
                "{}/api/v1/repos/{owner}/{repo}/releases?limit={PAGE_SIZE}&page={page}",
                self.forgejo_origin
                    .as_ref()
                    .map_or(origin, Url::as_str)
                    .trim_end_matches('/'),
            ),
        }
    }
}

impl Default for Catalog {
    fn default() -> Catalog {
        Catalog::new()
    }
}

fn has_next(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::LINK)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .any(|link| link.contains("rel=\"next\""))
}
