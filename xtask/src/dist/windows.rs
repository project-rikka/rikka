use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::builder::Built;
use crate::components::COMPONENTS;
use crate::dist::build::FILE_PREFIX;
use crate::dist::package::{self, Entries};
use crate::host;
use crate::release::Version;
use crate::shipped::Component;

const SYSTEM: &str = "windows-x86_64";

const TOOLCHAIN: &str = "RIKKA_TOOLCHAIN";

const LICENSES: &str = "licenses";

const HRTF: &str = "hrtf";

const NOTICES: [(&str, &str); 7] = [
    ("LICENSE", "licenses/rikka/LICENSE"),
    (
        "crates/graphics/THIRD_PARTY.md",
        "licenses/rikka/third-party/graphics.md",
    ),
    (
        "crates/media/THIRD_PARTY.md",
        "licenses/rikka/third-party/media.md",
    ),
    (
        "crates/model/THIRD_PARTY.md",
        "licenses/rikka/third-party/model.md",
    ),
    (
        "crates/physics/THIRD_PARTY.md",
        "licenses/rikka/third-party/physics.md",
    ),
    (
        "crates/text/THIRD_PARTY.md",
        "licenses/rikka/third-party/text.md",
    ),
    (
        "crates/physics/rikka-physics-fluid/THIRD_PARTY.md",
        "licenses/rikka/third-party/physics-fluid.md",
    ),
];

#[derive(Debug, Deserialize)]
struct Toolchain {
    windows: Tools,
    windows_runtime: PathBuf,
    icon_fonts: PathBuf,
    hrtf: PathBuf,
}

#[derive(Debug, Deserialize)]
struct Tools {
    objdump: PathBuf,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
struct Needs {
    libraries: BTreeSet<String>,
    licenses: BTreeSet<String>,
    icon_font_licenses: BTreeMap<String, String>,
    hrtf: bool,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    package: Package,
}

#[derive(Debug, Deserialize)]
struct Package {
    name: String,
    #[serde(default)]
    metadata: Metadata,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Metadata {
    rikka: Declared,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Declared {
    windows: Option<Needs>,
}

pub(crate) fn components() -> impl Iterator<Item = &'static Component> {
    COMPONENTS.iter().filter(|component| component.windows)
}

pub(crate) fn windows(
    workspace: &Path,
    built: &Built,
    version: Version,
    out: &Path,
) -> Result<Vec<PathBuf>> {
    let description = std::env::var_os(TOOLCHAIN)
        .with_context(|| format!("{TOOLCHAIN} is not set; run inside `nix develop`"))?;
    let toolchain: Toolchain = host::read_json(Path::new(&description))?;
    let declared = declared_needs(workspace)?;
    let mut archives = Vec::new();
    for component in components() {
        let archive = out.join(archive_name(component.id, version));
        host::create_parent(&archive)?;
        let entries = entries(workspace, &toolchain, &declared, built, component)?;
        package::pack(&toolchain.windows.objdump, &entries, &archive)?;
        println!(
            "packed {} {version} for Windows into {}",
            component.id,
            archive.display()
        );
        archives.push(archive);
    }
    Ok(archives)
}

fn entries(
    workspace: &Path,
    toolchain: &Toolchain,
    declared: &BTreeMap<String, Needs>,
    built: &Built,
    component: &Component,
) -> Result<Entries> {
    let mut entries = Entries::default();
    let mut libraries = BTreeSet::new();
    let mut licenses = BTreeSet::new();
    let mut font_licenses = BTreeMap::new();
    let mut hrtf = false;
    for program in component.session.programs {
        let source = built.program(program.name)?;
        entries.program(source, &format!("{}.exe", program.installed))?;
        for needs in built
            .packages(program.name)?
            .iter()
            .filter_map(|package| declared.get(package))
        {
            libraries.extend(&needs.libraries);
            licenses.extend(&needs.licenses);
            font_licenses.extend(&needs.icon_font_licenses);
            hrtf |= needs.hrtf;
        }
    }
    let runtime = &toolchain.windows_runtime;
    for library in libraries {
        entries.file(&runtime.join("bin").join(library), library)?;
    }
    for license in licenses {
        entries.tree(
            &runtime.join("share").join(LICENSES).join(license),
            &format!("{LICENSES}/{license}"),
        )?;
    }
    for (file, entry) in font_licenses {
        entries.file(&toolchain.icon_fonts.join(file), entry)?;
    }
    if hrtf {
        entries.tree(&toolchain.hrtf, HRTF)?;
    }
    for (file, entry) in NOTICES {
        entries.file(&workspace.join(file), entry)?;
    }
    Ok(entries)
}

fn declared_needs(workspace: &Path) -> Result<BTreeMap<String, Needs>> {
    let mut command = host::clean_command(&host::require("git")?);
    command
        .current_dir(workspace)
        .args(["ls-files", "--", "*Cargo.toml"]);
    let mut needs = BTreeMap::new();
    for path in host::output(&mut command)?.lines() {
        let text = host::read(&workspace.join(path))?;
        if !text.contains("[package.metadata.rikka.windows]") {
            continue;
        }
        let manifest: Manifest =
            toml::from_str(&text).with_context(|| format!("failed to parse {path}"))?;
        if let Some(windows) = manifest.package.metadata.rikka.windows {
            needs.insert(manifest.package.name, windows);
        }
    }
    Ok(needs)
}

pub(crate) fn archive_name(id: &str, version: Version) -> String {
    format!("{FILE_PREFIX}{id}-{version}-{SYSTEM}.zip")
}
