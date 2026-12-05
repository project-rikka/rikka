#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RuntimeId {
    Sniper,
    SteamRt4,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Channel {
    #[default]
    Stable,
    Beta,
}

#[derive(Debug)]
pub(crate) struct Spec {
    pub(crate) id: RuntimeId,
    pub(crate) app_id: u32,
    pub(crate) name: &'static str,
    pub(crate) title: &'static str,
    pub(crate) suite: &'static str,
    pub(crate) archive: &'static str,
}

const RUNTIMES: [Spec; 2] = [
    Spec {
        id: RuntimeId::Sniper,
        app_id: 1_628_350,
        name: "sniper",
        title: "Steam Linux Runtime 3.0 (sniper)",
        suite: "steamrt3",
        archive: "SteamLinuxRuntime_sniper.tar.xz",
    },
    Spec {
        id: RuntimeId::SteamRt4,
        app_id: 4_183_110,
        name: "steamrt4",
        title: "Steam Linux Runtime 4.0",
        suite: "steamrt4",
        archive: "SteamLinuxRuntime_4.tar.xz",
    },
];

const _: () = {
    let mut index = 0;
    while index < RUNTIMES.len() {
        assert!(RUNTIMES[index].id as usize == index);
        index += 1;
    }
};

impl RuntimeId {
    pub fn all() -> impl Iterator<Item = RuntimeId> {
        RUNTIMES.iter().map(|spec| spec.id)
    }

    #[must_use]
    pub fn from_app_id(app_id: u32) -> Option<RuntimeId> {
        RUNTIMES
            .iter()
            .find(|spec| spec.app_id == app_id)
            .map(|spec| spec.id)
    }

    #[must_use]
    pub fn app_id(self) -> u32 {
        self.spec().app_id
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        self.spec().name
    }

    #[must_use]
    pub fn title(self) -> &'static str {
        self.spec().title
    }

    pub(crate) fn spec(self) -> &'static Spec {
        &RUNTIMES[self as usize]
    }
}

impl Channel {
    pub(crate) fn pointer(self) -> &'static str {
        match self {
            Channel::Stable => "latest-container-runtime-depot.txt",
            Channel::Beta => "latest-container-runtime-public-beta.txt",
        }
    }
}
