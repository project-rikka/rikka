use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Toolchain {
    pub(crate) rust: PathBuf,
    pub(crate) bash: String,
    pub(crate) image: String,
    path: String,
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
    hrtf: String,
    fontconfig_file: String,
    xdg_data_dirs: String,
    ssl_cert_file: String,
}

impl Toolchain {
    pub(crate) fn read(description: &Path) -> Result<Self> {
        let text = std::fs::read(description)
            .with_context(|| format!("failed to read {}", description.display()))?;
        serde_json::from_slice(&text)
            .with_context(|| format!("failed to parse {}", description.display()))
    }

    pub(crate) fn program(&self, name: &str) -> PathBuf {
        self.rust.join("bin").join(name)
    }

    pub(crate) fn rustc(&self) -> String {
        self.program("rustc").to_string_lossy().into_owned()
    }

    pub(crate) fn environment(&self) -> Vec<(String, String)> {
        [
            ("LIBRARY_PATH", &self.library_path),
            ("NIX_CFLAGS_COMPILE", &self.cflags),
            ("PATH", &self.path),
            ("PKG_CONFIG_PATH", &self.pkg_config_path),
        ]
        .map(|(name, value)| (name.to_owned(), value.clone()))
        .to_vec()
    }

    pub(crate) fn generators(&self) -> Vec<(String, String)> {
        [
            ("RIKKA_ICON_FONTS", &self.icon_fonts),
            ("RIKKA_ICON_LISTINGS", &self.icon_listings),
            ("RIKKA_RUST_BINDINGS", &self.rust_bindings),
            ("RIKKA_SLANGC", &self.slangc),
        ]
        .map(|(name, value)| (name.to_owned(), value.clone()))
        .to_vec()
    }

    pub(crate) fn test_environment(&self) -> Vec<(String, String)> {
        [
            ("FONTCONFIG_FILE", &self.fontconfig_file),
            ("PATH", &self.path),
            ("RIKKA_GRAMMAR_PATH", &self.grammars),
            ("RIKKA_HRTF_PATH", &self.hrtf),
            ("RIKKA_ICON_FONT_PATH", &self.icon_fonts),
            ("SSL_CERT_FILE", &self.ssl_cert_file),
            ("XDG_DATA_DIRS", &self.xdg_data_dirs),
        ]
        .map(|(name, value)| (name.to_owned(), value.clone()))
        .to_vec()
    }

    pub(crate) fn link_flags(&self) -> Vec<String> {
        [
            "-Clinker-features=-lld".to_owned(),
            "-Clink-self-contained=-linker".to_owned(),
            "-Clink-arg=-fuse-ld=mold".to_owned(),
            format!("-Clink-arg=-B{}", self.mold),
            "-Clink-arg=-Wl,-z,pack-relative-relocs".to_owned(),
            "-Clink-arg=-Wl,--hash-style=gnu".to_owned(),
            "-Clink-arg=-Wl,--icf=all".to_owned(),
        ]
        .to_vec()
    }

    pub(crate) fn runpath_flag(&self) -> String {
        format!("-Clink-arg=-Wl,-rpath,{}", self.runpath)
    }

    pub(crate) fn target_cfg(&self) -> Result<Vec<(String, Option<String>)>> {
        let output = Command::new(self.program("rustc"))
            .args(["--print=cfg"])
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
}
