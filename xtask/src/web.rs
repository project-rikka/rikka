use std::path::Path;
use std::sync::OnceLock;

use anyhow::{Context, Result};
use rikka_net::blocking::Client;
use rikka_net::{Bytes, Checksum};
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
    client()
        .download(url, &archive)
        .checksum(Checksum::sha256(sha256)?)
        .spawn()
        .join()
        .with_context(|| format!("fetching {url}"))?;
    let mut command = host::clean_command(&host::require("tar")?);
    command
        .args(["--extract", "--strip-components=1", "--file"])
        .arg(&archive)
        .arg("--directory")
        .arg(folder);
    host::run(&mut command)?;
    host::remove(&archive)
}
