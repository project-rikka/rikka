#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    GeProton,
    DwProton,
    ProtonCachyOs,
    ProtonEm,
    UmuProton,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Forge {
    GitHub {
        owner: &'static str,
        repo: &'static str,
    },
    Forgejo {
        origin: &'static str,
        owner: &'static str,
        repo: &'static str,
    },
}

#[derive(Debug)]
pub(crate) struct Source {
    pub(crate) family: Family,
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) forge: Forge,
    pub(crate) tag_prefix: &'static str,
    pub(crate) tool_prefix: &'static str,
    pub(crate) asset_marker: Option<&'static str>,
}

const SOURCES: [Source; 5] = [
    Source {
        family: Family::GeProton,
        id: "ge-proton",
        name: "GE-Proton",
        forge: Forge::GitHub {
            owner: "GloriousEggroll",
            repo: "proton-ge-custom",
        },
        tag_prefix: "GE-Proton",
        tool_prefix: "GE-Proton",
        asset_marker: None,
    },
    Source {
        family: Family::DwProton,
        id: "dwproton",
        name: "dwproton",
        forge: Forge::Forgejo {
            origin: "https://dawn.wine",
            owner: "dawn-winery",
            repo: "dwproton",
        },
        tag_prefix: "dwproton-",
        tool_prefix: "dwproton-",
        asset_marker: None,
    },
    Source {
        family: Family::ProtonCachyOs,
        id: "proton-cachyos",
        name: "Proton-CachyOS",
        forge: Forge::GitHub {
            owner: "CachyOS",
            repo: "proton-cachyos",
        },
        tag_prefix: "cachyos-",
        tool_prefix: "proton-cachyos-",
        asset_marker: Some("-slr-"),
    },
    Source {
        family: Family::ProtonEm,
        id: "proton-em",
        name: "Proton-EM",
        forge: Forge::GitHub {
            owner: "BananaWorks07",
            repo: "Proton",
        },
        tag_prefix: "EM-",
        tool_prefix: "proton-EM-",
        asset_marker: None,
    },
    Source {
        family: Family::UmuProton,
        id: "umu-proton",
        name: "UMU-Proton",
        forge: Forge::GitHub {
            owner: "Open-Wine-Components",
            repo: "umu-proton",
        },
        tag_prefix: "UMU-Proton-",
        tool_prefix: "UMU-Proton-",
        asset_marker: None,
    },
];

const _: () = {
    let mut index = 0;
    while index < SOURCES.len() {
        assert!(SOURCES[index].family as usize == index);
        index += 1;
    }
};

impl Family {
    pub fn all() -> impl Iterator<Item = Family> {
        SOURCES.iter().map(|source| source.family)
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Family> {
        SOURCES
            .iter()
            .find(|source| source.id == id)
            .map(|source| source.family)
    }

    #[must_use]
    pub fn id(self) -> &'static str {
        self.source().id
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        self.source().name
    }

    #[must_use]
    pub fn homepage(self) -> String {
        match self.source().forge {
            Forge::GitHub { owner, repo } => format!("https://github.com/{owner}/{repo}"),
            Forge::Forgejo {
                origin,
                owner,
                repo,
            } => format!("{origin}/{owner}/{repo}"),
        }
    }

    pub(crate) fn source(self) -> &'static Source {
        &SOURCES[self as usize]
    }

    pub(crate) fn sources() -> &'static [Source] {
        &SOURCES
    }
}
