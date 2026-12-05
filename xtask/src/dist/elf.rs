use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};

use crate::host;

const NEEDED_MARKER: &str = "(NEEDED)";

const GLIBC_VERSION_MARKER: &str = "Name: GLIBC_";

pub(crate) struct Linked {
    pub(crate) needed: BTreeSet<String>,
    pub(crate) glibc: Option<GlibcVersion>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct GlibcVersion(Vec<u32>);

impl std::fmt::Display for GlibcVersion {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let parts: Vec<String> = self.0.iter().map(u32::to_string).collect();
        formatter.write_str(&parts.join("."))
    }
}

pub(crate) fn linked(object: &Path) -> Result<Linked> {
    let dynamic = readelf(["--dynamic", "--wide"], object)?;
    let needed = dynamic
        .lines()
        .filter(|line| line.contains(NEEDED_MARKER))
        .filter_map(|line| Some(line.split_once('[')?.1.split_once(']')?.0.to_owned()))
        .collect();
    let versions = readelf(["--version-info", "--wide"], object)?;
    let glibc = versions
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once(GLIBC_VERSION_MARKER)?;
            let version = rest.split_whitespace().next()?;
            version
                .split('.')
                .map(str::parse)
                .collect::<Result<Vec<u32>, _>>()
                .ok()
                .map(GlibcVersion)
        })
        .max();
    Ok(Linked { needed, glibc })
}

fn readelf<const N: usize>(options: [&str; N], object: &Path) -> Result<String> {
    host::output(
        Command::new(host::require("readelf")?)
            .args(options)
            .arg(object),
    )
    .with_context(|| format!("failed to read the ELF headers of {}", object.display()))
}
