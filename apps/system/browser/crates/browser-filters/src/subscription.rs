#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Subscription {
    pub name: &'static str,
    pub url: &'static str,
    pub trusted: bool,
}

const fn list(name: &'static str, url: &'static str) -> Subscription {
    Subscription {
        name,
        url,
        trusted: false,
    }
}

const fn trusted(name: &'static str, url: &'static str) -> Subscription {
    Subscription {
        name,
        url,
        trusted: true,
    }
}

const EVERYWHERE: [Subscription; 7] = [
    list("easylist", "https://easylist.to/easylist/easylist.txt"),
    list(
        "easyprivacy",
        "https://easylist.to/easylist/easyprivacy.txt",
    ),
    trusted(
        "ublock-filters",
        "https://ublockorigin.github.io/uAssets/filters/filters.min.txt",
    ),
    trusted(
        "ublock-privacy",
        "https://ublockorigin.github.io/uAssets/filters/privacy.min.txt",
    ),
    trusted(
        "ublock-badware",
        "https://ublockorigin.github.io/uAssets/filters/badware.min.txt",
    ),
    trusted(
        "ublock-quick-fixes",
        "https://ublockorigin.github.io/uAssets/filters/quick-fixes.min.txt",
    ),
    trusted(
        "ublock-unbreak",
        "https://ublockorigin.github.io/uAssets/filters/unbreak.min.txt",
    ),
];

const REGIONAL: [(&[&str], Subscription); 8] = [
    (
        &["ru"],
        list(
            "adguard-russian",
            "https://filters.adtidy.org/extension/ublock/filters/1.txt",
        ),
    ),
    (
        &["de"],
        list(
            "adguard-german",
            "https://filters.adtidy.org/extension/ublock/filters/6.txt",
        ),
    ),
    (
        &["ja"],
        list(
            "adguard-japanese",
            "https://filters.adtidy.org/extension/ublock/filters/7.txt",
        ),
    ),
    (
        &["nl"],
        list(
            "adguard-dutch",
            "https://filters.adtidy.org/extension/ublock/filters/8.txt",
        ),
    ),
    (
        &["es", "pt"],
        list(
            "adguard-spanish-portuguese",
            "https://filters.adtidy.org/extension/ublock/filters/9.txt",
        ),
    ),
    (
        &["tr"],
        list(
            "adguard-turkish",
            "https://filters.adtidy.org/extension/ublock/filters/13.txt",
        ),
    ),
    (
        &["fr"],
        list(
            "adguard-french",
            "https://filters.adtidy.org/extension/ublock/filters/16.txt",
        ),
    ),
    (
        &["zh"],
        list(
            "adguard-chinese",
            "https://filters.adtidy.org/extension/ublock/filters/224.txt",
        ),
    ),
];

#[must_use]
pub fn subscriptions<S: AsRef<str>>(languages: &[S]) -> Vec<Subscription> {
    let primary = |language: &S| {
        language
            .as_ref()
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    let read: Vec<String> = languages.iter().map(primary).collect();
    let regional = REGIONAL
        .iter()
        .filter(|(spoken, _)| {
            spoken
                .iter()
                .any(|language| read.iter().any(|read| read == language))
        })
        .map(|(_, subscription)| *subscription);
    EVERYWHERE.into_iter().chain(regional).collect()
}
