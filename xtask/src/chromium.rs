use std::path::Path;

use anyhow::{Result, bail};
use serde::Deserialize;

use crate::{host, web};

const PIN: &str = "engine/chromium/upstream.json";

#[derive(Debug, Deserialize)]
struct Pin {
    url: String,
    sha256: String,
}

pub(crate) fn unpack(workspace: &Path, folder: &Path) -> Result<()> {
    let pin: Pin = host::read_json(&workspace.join(PIN))?;
    let archive = folder.with_extension("tar.zst");
    host::write(&archive, web::bytes(&pin.url)?)?;
    let found = host::sha256_file(&archive)?;
    if found != pin.sha256 {
        bail!(
            "{} has the SHA-256 {found} instead of {}",
            pin.url,
            pin.sha256
        );
    }
    host::reset_dir(folder)?;
    let mut command = host::clean_command(&host::require("tar")?);
    command
        .args(["--extract", "--zstd", "--strip-components=1", "--file"])
        .arg(&archive)
        .arg("--directory")
        .arg(folder);
    host::run(&mut command)?;
    host::remove(&archive)
}
