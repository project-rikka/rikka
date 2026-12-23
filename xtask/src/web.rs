use std::path::Path;
use std::sync::OnceLock;

use anyhow::{Context, Result, bail};
use rikka_net::Bytes;
use rikka_net::blocking::Client;
use serde::de::DeserializeOwned;

use crate::host;

fn client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(Client::new)
}

pub(crate) fn text(url: &str) -> Result<String> {
    client()
        .get_text(url)
        .with_context(|| format!("fetching {url}"))
}

pub(crate) fn bytes(url: &str) -> Result<Bytes> {
    client()
        .get_bytes(url)
        .with_context(|| format!("fetching {url}"))
}

pub(crate) fn json<T: DeserializeOwned>(url: &str) -> Result<T> {
    serde_json::from_str(&text(url)?).with_context(|| format!("unexpected document at {url}"))
}

pub(crate) fn unpack(url: &str, sha256: &str, folder: &Path) -> Result<()> {
    host::reset_dir(folder)?;
    let archive = folder.with_added_extension("archive");
    host::write(&archive, bytes(url)?)?;
    let found = host::sha256_file(&archive)?;
    if found != sha256 {
        bail!("{url} has the SHA-256 {found} instead of {sha256}");
    }
    let mut command = host::clean_command(&host::require("tar")?);
    command
        .args(["--extract", "--strip-components=1", "--file"])
        .arg(&archive)
        .arg("--directory")
        .arg(folder);
    host::run(&mut command)?;
    host::remove(&archive)
}
