use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::actions::owned;
use crate::executor::Sandbox;

pub(crate) const LINUX: &str = "x86_64-unknown-linux-gnu";
const CC_READS_NIX_FLAGS: &str = "NIX_CC_WRAPPER_TARGET_HOST_x86_64_unknown_linux_gnu";
const STORE: &str = "/nix/store/";
const STORE_HASH: usize = 32;
const INTERPRETER: &str = "/lib64/ld-linux-x86-64.so.2";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Image {
    Core,
    Cross,
    Graphics,
}

#[derive(Clone, Debug)]
pub(crate) struct Images {
    pub(crate) core: String,
    pub(crate) cross: String,
    pub(crate) graphics: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Linkage {
    Session,
    Portable,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Toolchain {
    pub(crate) rust: PathBuf,
    pub(crate) rust_cross: PathBuf,
    pub(crate) bash: String,
    pub(crate) path: String,
    pub(crate) windows: Windows,
    pub(crate) windows_runtime: String,
    pub(crate) patchelf: String,
    pub(crate) chromium_interpreter: String,
    pub(crate) chromium_runpath: String,
    image: String,
    cross_image: String,
    graphics_image: String,
    bwrap: PathBuf,
    accounts: PathBuf,
    mold: String,
    runpath: String,
    library_path: String,
    pkg_config_path: String,
    cflags: String,
    rust_bindings: String,
    slangc: String,
    icon_fonts: String,
    icon_listings: String,
    grammars: String,
    pub(crate) hrtf: String,
    mesa: String,
    lavapipe: String,
    discord_krisp: String,
    fontconfig_file: String,
    xdg_data_dirs: String,
    ssl_cert_file: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Windows {
    pub(crate) target: String,
    cc: String,
    ar: String,
    windres: String,
    opus: String,
}

impl Toolchain {
    pub(crate) fn read(description: &Path) -> Result<Self> {
        let text = std::fs::read(description)
            .with_context(|| format!("failed to read {}", description.display()))?;
        serde_json::from_slice(&text)
            .with_context(|| format!("failed to parse {}", description.display()))
    }

    pub(crate) fn images(&self) -> Images {
        Images {
            core: self.image.clone(),
            cross: self.cross_image.clone(),
            graphics: self.graphics_image.clone(),
        }
    }

    pub(crate) fn sandbox(&self) -> Sandbox {
        Sandbox {
            bwrap: self.bwrap.clone(),
            tools: self.path.clone().into(),
            accounts: self.accounts.clone(),
        }
    }

    pub(crate) fn program(&self, name: &str) -> PathBuf {
        self.rust.join("bin").join(name)
    }

    pub(crate) fn program_text(&self, name: &str) -> String {
        self.program(name).to_string_lossy().into_owned()
    }

    pub(crate) fn environment(&self) -> Vec<(String, String)> {
        owned([
            ("LIBRARY_PATH", &self.library_path),
            ("NIX_CFLAGS_COMPILE", &self.cflags),
            ("PATH", &self.path),
            ("PKG_CONFIG_PATH", &self.pkg_config_path),
        ])
    }

    pub(crate) fn script_environment(&self) -> Vec<(String, String)> {
        let mut environment = self.environment();
        environment.extend(owned([(CC_READS_NIX_FLAGS, "1")]));
        environment
    }

    pub(crate) fn windows_environment(&self) -> Vec<(String, String)> {
        let target = self.windows.target.replace('-', "_");
        let mut environment = owned([
            ("OPUS_LIB_DIR", &self.windows.opus),
            ("OPUS_LIB_STATIC", "true"),
            ("PATH", &self.path),
            ("RIKKA_WINDRES", &self.windows.windres),
            ("RIKKA_WINDOWS_RUNTIME", &self.windows_runtime),
        ]);
        environment.extend([
            (format!("CC_{target}"), self.windows.cc.clone()),
            (format!("CXX_{target}"), format!("{}++", self.windows.cc)),
            (format!("AR_{target}"), self.windows.ar.clone()),
        ]);
        environment
    }

    pub(crate) fn generators(&self) -> Vec<(String, String)> {
        owned([
            ("RIKKA_ICON_FONTS", &self.icon_fonts),
            ("RIKKA_ICON_LISTINGS", &self.icon_listings),
            ("RIKKA_SLANGC", &self.slangc),
        ])
    }

    pub(crate) fn bindings(&self) -> (String, String) {
        ("RIKKA_RUST_BINDINGS".to_owned(), self.rust_bindings.clone())
    }

    pub(crate) fn shipped(&self) -> Vec<(String, String)> {
        owned([
            ("RIKKA_GRAMMAR_PATH", &self.grammars),
            ("RIKKA_HRTF_PATH", &self.hrtf),
            ("RIKKA_ICON_FONT_PATH", &self.icon_fonts),
            ("RIKKA_MESA_PATH", &self.mesa),
        ])
    }

    pub(crate) fn test_environment(&self) -> Vec<(String, String)> {
        let mut environment = self.shipped();
        environment.extend(owned([
            ("FONTCONFIG_FILE", &self.fontconfig_file),
            ("LANG", "C.UTF-8"),
            ("PATH", &self.path),
            ("RIKKA_DISCORD_KRISP", &self.discord_krisp),
            ("RIKKA_SLANGC", &self.slangc),
            ("SSL_CERT_FILE", &self.ssl_cert_file),
            ("TZ", "UTC"),
            ("XDG_DATA_DIRS", &self.xdg_data_dirs),
        ]));
        environment
    }

    pub(crate) fn software_rendering(&self) -> Vec<(String, String)> {
        owned([
            ("GALLIVM_PERF", "nopt"),
            ("LP_NUM_THREADS", "2"),
            ("VK_DRIVER_FILES", &self.lavapipe),
            ("VK_LOADER_LAYERS_DISABLE", "~implicit~"),
        ])
    }

    pub(crate) fn link_flags(&self) -> Vec<String> {
        vec![
            "-Clinker-features=-lld".to_owned(),
            "-Clink-self-contained=-linker".to_owned(),
            "-Clink-arg=-fuse-ld=mold".to_owned(),
            format!("-Clink-arg=-B{}", self.mold),
            "-Clink-arg=-Wl,-z,pack-relative-relocs".to_owned(),
            "-Clink-arg=-Wl,--hash-style=gnu".to_owned(),
            "-Clink-arg=-Wl,--icf=all".to_owned(),
        ]
    }

    pub(crate) fn windows_link_flags(&self) -> Vec<String> {
        vec![
            format!("-Clinker={}", self.windows.cc),
            "-Clink-arg=-static".to_owned(),
            "-Clink-arg=-Wl,--icf=all".to_owned(),
        ]
    }

    pub(crate) fn linkage_flag(&self, linkage: Linkage) -> String {
        match linkage {
            Linkage::Session => format!("-Clink-arg=-Wl,-rpath,{}", self.runpath),
            Linkage::Portable => format!("-Clink-arg=-Wl,--dynamic-linker={INTERPRETER}"),
        }
    }

    pub(crate) fn target_cfg(&self, target: &str) -> Result<Vec<(String, Option<String>)>> {
        let output = Command::new(self.program("rustc"))
            .args(["--print=cfg", "--target", target])
            .output()
            .context("failed to start rustc")?;
        if !output.status.success() {
            bail!("rustc --print=cfg failed: {}", output.status);
        }
        let listed = String::from_utf8(output.stdout).context("rustc printed invalid UTF-8")?;
        Ok(listed
            .lines()
            .map(|line| match line.split_once('=') {
                Some((name, value)) => (name.to_owned(), Some(value.trim_matches('"').to_owned())),
                None => (line.to_owned(), None),
            })
            .collect())
    }

    pub(crate) fn core_paths(&self) -> Vec<PathBuf> {
        [
            &self.path,
            &self.mold,
            &self.slangc,
            &self.rust_bindings,
            &self.icon_fonts,
            &self.library_path,
            &self.fontconfig_file,
            &self.discord_krisp,
        ]
        .into_iter()
        .flat_map(|paths| store_paths(paths.as_bytes()))
        .chain([self.bwrap.clone(), self.accounts.clone()])
        .collect()
    }

    pub(crate) fn cross_paths(&self) -> Vec<PathBuf> {
        vec![
            self.rust_cross.clone(),
            PathBuf::from(&self.windows.cc),
            PathBuf::from(&self.windows_runtime),
        ]
    }

    pub(crate) fn graphics_paths(&self) -> Vec<PathBuf> {
        vec![PathBuf::from(&self.lavapipe), PathBuf::from(&self.patchelf)]
    }
}

pub(crate) fn realise(flake: &Path, paths: &[PathBuf]) -> Result<()> {
    let missing = || paths.iter().find(|path| !path.exists());
    if missing().is_none() {
        return Ok(());
    }
    let nix = |arguments: &[&str]| {
        let mut command = Command::new("nix");
        command
            .args(["--extra-experimental-features", "nix-command flakes"])
            .args(arguments)
            .current_dir(flake);
        command
    };
    let holds = |bundle: &str| match bundle {
        "host" => 0,
        "sandbox" => 1,
        "programs" => 2,
        "core" => 3,
        _ => 4,
    };
    let listed = nix(&["eval", "--json", ".#build.bundles", "--apply"])
        .arg("builtins.attrNames")
        .output()
        .context("failed to start nix")?;
    if !listed.status.success() {
        bail!(
            "nix failed to list the toolchain's bundles:\n{}",
            String::from_utf8_lossy(&listed.stderr)
        );
    }
    let mut bundles: Vec<String> = serde_json::from_slice(&listed.stdout)?;
    bundles.sort_by_key(|bundle| holds(bundle));
    for bundle in bundles {
        eprintln!("fetching the toolchain's `{bundle}` bundle");
        let status = nix(&["build", "--no-link"])
            .arg(format!(".#build.bundles.{bundle}"))
            .status()
            .context("failed to start nix")?;
        if !status.success() {
            bail!("nix failed to build the bundle {bundle}");
        }
        if missing().is_none() {
            return Ok(());
        }
    }
    match missing() {
        Some(path) => bail!("no bundle of the flake holds {}", path.display()),
        None => Ok(()),
    }
}

pub fn store_paths(bytes: &[u8]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let store = STORE.as_bytes();
    let mut at = 0;
    while let Some(next) = find(&bytes[at..], store) {
        let start = at + next;
        let rest = &bytes[start + store.len()..];
        let length = rest
            .iter()
            .take_while(|byte| byte.is_ascii_alphanumeric() || b"+._?=-".contains(byte))
            .count();
        let name = &rest[..length];
        if length > STORE_HASH + 1
            && name[STORE_HASH] == b'-'
            && name[..STORE_HASH]
                .iter()
                .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase())
        {
            let path = format!("{STORE}{}", String::from_utf8_lossy(name));
            found.push(path.into());
        }
        at = start + store.len();
    }
    found.sort();
    found.dedup();
    found
}

fn find(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    let mut at = 0;
    while let Some(next) = bytes[at..].iter().position(|byte| *byte == wanted[0]) {
        let start = at + next;
        if bytes[start..].starts_with(wanted) {
            return Some(start);
        }
        at = start + 1;
    }
    None
}
