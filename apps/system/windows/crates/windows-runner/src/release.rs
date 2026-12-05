use std::str::FromStr;

use rikka_net::{Checksum, ChecksumAlgorithm, Url};
use serde::{Deserialize, Deserializer};

use crate::family::{Family, Source};
use crate::version::Version;

const ARCHIVE_EXTENSIONS: [&str; 3] = [".tar.gz", ".tar.xz", ".tar.zst"];

pub(crate) const ARCH_SUFFIX: &str = "-x86_64";

const FOREIGN_MARKERS: [&str; 4] = ["aarch64", "arm64", "x86_64", "llvm"];

const CHECKSUM_FILES: [(&str, ChecksumAlgorithm); 2] = [
    (".sha512sum", ChecksumAlgorithm::Sha512),
    (".sha256sum", ChecksumAlgorithm::Sha256),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub family: Family,
    pub tag: String,
    pub title: String,
    pub version: Version,
    pub published: Option<jiff::Timestamp>,
    pub prerelease: bool,
    pub asset: Asset,
    pub verification: Verification,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: Url,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verification {
    ChecksumFile {
        url: Url,
        algorithm: ChecksumAlgorithm,
    },
    Digest(Checksum),
    Unverified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Exact,
    Unmarked,
}

#[derive(Deserialize)]
struct Listed {
    tag_name: String,
    name: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<ListedAsset>,
}

#[derive(Deserialize)]
struct ListedAsset {
    name: String,
    size: u64,
    #[serde(deserialize_with = "url")]
    browser_download_url: Url,
    digest: Option<String>,
}

fn url<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Url, D::Error> {
    let text = String::deserialize(deserializer)?;
    Url::parse(&text).map_err(serde::de::Error::custom)
}

impl Asset {
    pub(crate) fn stem(&self) -> &str {
        archive_stem(&self.name).unwrap_or(&self.name)
    }
}

pub(crate) fn from_listing(source: &Source, json: &[u8]) -> serde_json::Result<Vec<Release>> {
    let listed: Vec<Listed> = serde_json::from_slice(json)?;
    Ok(listed
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| release.into_release(source))
        .collect())
}

impl Listed {
    fn into_release(self, source: &Source) -> Option<Release> {
        let (asset, stem) = self
            .assets
            .iter()
            .filter_map(|asset| {
                let stem = archive_stem(&asset.name)?;
                Some((fit(stem, source.asset_marker)?, asset, stem))
            })
            .min_by_key(|(fit, ..)| *fit)
            .map(|(_, asset, stem)| (asset, stem))?;
        let verification = verification(&self.assets, asset, stem);
        let version = self
            .tag_name
            .strip_prefix(source.tag_prefix)
            .unwrap_or(&self.tag_name);
        Some(Release {
            family: source.family,
            version: Version::new(version),
            title: self.name.clone().unwrap_or_else(|| self.tag_name.clone()),
            published: self
                .published_at
                .as_deref()
                .and_then(|published| jiff::Timestamp::from_str(published).ok()),
            prerelease: self.prerelease,
            asset: Asset {
                name: asset.name.clone(),
                url: asset.browser_download_url.clone(),
                size: asset.size,
            },
            verification,
            tag: self.tag_name,
        })
    }
}

fn archive_stem(name: &str) -> Option<&str> {
    ARCHIVE_EXTENSIONS
        .iter()
        .find_map(|extension| name.strip_suffix(extension))
}

fn fit(stem: &str, marker: Option<&str>) -> Option<Fit> {
    if marker.is_some_and(|marker| !stem.contains(marker)) {
        return None;
    }
    if stem.ends_with(ARCH_SUFFIX) {
        return Some(Fit::Exact);
    }
    if FOREIGN_MARKERS.iter().any(|marker| stem.contains(marker)) {
        return None;
    }
    Some(Fit::Unmarked)
}

fn verification(assets: &[ListedAsset], archive: &ListedAsset, stem: &str) -> Verification {
    let file = CHECKSUM_FILES.iter().find_map(|(extension, algorithm)| {
        let name = format!("{stem}{extension}");
        assets
            .iter()
            .find(|asset| asset.name == name)
            .map(|asset| Verification::ChecksumFile {
                url: asset.browser_download_url.clone(),
                algorithm: *algorithm,
            })
    });
    file.or_else(|| {
        archive
            .digest
            .as_deref()
            .and_then(digest)
            .map(Verification::Digest)
    })
    .unwrap_or(Verification::Unverified)
}

fn digest(digest: &str) -> Option<Checksum> {
    let (algorithm, hex) = digest.split_once(':')?;
    match algorithm {
        "sha256" => Checksum::sha256(hex).ok(),
        "sha512" => Checksum::sha512(hex).ok(),
        _ => None,
    }
}
