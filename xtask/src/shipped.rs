use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Program {
    pub(crate) target: &'static str,
    pub(crate) installed: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DataFile {
    pub(crate) source: &'static str,
    pub(crate) into: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Supplied {
    pub(crate) tree: &'static str,
    pub(crate) file: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SymbolicIcon {
    pub(crate) application: &'static str,
    pub(crate) symbol: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Completion {
    pub(crate) target: &'static str,
    pub(crate) into: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Contents {
    pub(crate) programs: &'static [Program],
    pub(crate) data: &'static [DataFile],
    pub(crate) templates: &'static [DataFile],
    pub(crate) icons: &'static [SymbolicIcon],
    pub(crate) completions: &'static [Completion],
}

impl Contents {
    pub(crate) const EMPTY: Contents = Contents {
        programs: &[],
        data: &[],
        templates: &[],
        icons: &[],
        completions: &[],
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Offer {
    Required,
    Selected,
    Offered,
    Live,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum About {
    Entry,
    Text {
        name: &'static str,
        summary: &'static str,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Component {
    pub(crate) id: &'static str,
    pub(crate) about: About,
    pub(crate) offer: Offer,
    pub(crate) windows: Option<&'static str>,
    pub(crate) pam: &'static [&'static str],
    pub(crate) session: Contents,
    pub(crate) system: Contents,
}

impl Component {
    pub(crate) const BASE: &'static str = "base";

    pub(crate) fn contents(&self) -> [Contents; 2] {
        [self.session, self.system]
    }

    pub(crate) const fn on_windows(self, zip: &'static str) -> Component {
        Component {
            windows: Some(zip),
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Provision {
    Flake,
    Asset,
    Built {
        development: &'static str,
        package: &'static str,
        runtime: &'static str,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Shared {
    pub(crate) name: &'static str,
    pub(crate) library: &'static str,
    pub(crate) provision: Provision,
    pub(crate) found_by: &'static str,
    pub(crate) into: &'static str,
}

pub(crate) const SHARED: &[Shared] = &[
    Shared {
        name: "chromium",
        library: "//crates/web/rikka-web",
        provision: Provision::Built {
            development: "//engine/chromium:launcher",
            package: "//engine/chromium:chromium",
            runtime: "chromium-runtime",
        },
        found_by: "RIKKA_CHROMIUM_PATH",
        into: "lib/rikka-chromium",
    },
    Shared {
        name: "grammars",
        library: "//crates/foundation/rikka-grammars",
        provision: Provision::Asset,
        found_by: "RIKKA_GRAMMAR_PATH",
        into: "lib/rikka/grammars",
    },
    Shared {
        name: "hrtf",
        library: "//crates/media/rikka-spatial-audio",
        provision: Provision::Asset,
        found_by: "RIKKA_HRTF_PATH",
        into: "share/rikka/hrtf",
    },
    Shared {
        name: "icon-fonts",
        library: "//crates/graphics/rikka-text",
        provision: Provision::Flake,
        found_by: "RIKKA_ICON_FONT_PATH",
        into: "share/rikka/fonts",
    },
    Shared {
        name: "mesa",
        library: "//crates/graphics/rikka-gpu-drivers",
        provision: Provision::Flake,
        found_by: "RIKKA_MESA_PATH",
        into: "lib/rikka-mesa",
    },
    Shared {
        name: "wine",
        library: "//apps/system/wine/crates/wine-launch",
        provision: Provision::Flake,
        found_by: "RIKKA_WINE_PATH",
        into: "lib/rikka-wine",
    },
];

pub(crate) const MATERIAL_LISTING: Supplied = Supplied {
    tree: "icon-listings",
    file: "MaterialSymbolsRounded.codepoints",
};

pub(crate) const MATERIAL_FONT: Supplied = Supplied {
    tree: "icon-fonts",
    file: "MaterialSymbolsRounded.ttf",
};

pub(crate) const SYMBOLIC_ICON_DIRECTORY: &str = "share/icons/hicolor/symbolic/apps";

pub(crate) const APPLICATIONS_DIRECTORY: &str = "share/applications";

pub(crate) const PORTALS: &str = "share/xdg-desktop-portal/portals";

pub(crate) const fn named(target: &'static str, installed: &'static str) -> Program {
    Program { target, installed }
}

pub(crate) const fn data_file(source: &'static str, into: &'static str) -> DataFile {
    DataFile { source, into }
}

pub(crate) const fn icon(application: &'static str, symbol: &'static str) -> SymbolicIcon {
    SymbolicIcon {
        application,
        symbol,
    }
}
