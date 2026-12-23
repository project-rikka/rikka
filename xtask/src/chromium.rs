use std::path::Path;

use anyhow::Result;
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
    web::unpack(&pin.url, &pin.sha256, folder)
}
