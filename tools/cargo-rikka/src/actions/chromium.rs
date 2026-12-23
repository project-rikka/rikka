use std::path::Path;

use anyhow::{Context, Result};

use super::{Action, owned};
use crate::plan::Archive;
use crate::toolchain::{Image, Toolchain};
use crate::tree::File;

const PIN: &str = "engine/chromium/upstream.json";
const ARCHIVE: &str = "engine.tar.zst";
const SCRIPT: &str = include_str!("chromium.sh");

pub(crate) const LAUNCHER: &str = "launcher";

pub(crate) fn pin(root: &Path) -> Result<Archive> {
    let path = root.join(PIN);
    let text =
        std::fs::read(&path).with_context(|| format!("failed to read {}", path.display()))?;
    serde_json::from_slice(&text).with_context(|| format!("failed to parse {}", path.display()))
}

pub(crate) fn launcher(toolchain: &Toolchain, archive: File) -> Result<Action> {
    let mut action = Action::new(
        "unpack Chromium".to_owned(),
        [
            &toolchain.bash,
            "-c",
            SCRIPT,
            "chromium",
            ARCHIVE,
            &toolchain.patchelf,
            &toolchain.chromium_interpreter,
            &toolchain.chromium_runpath,
            &toolchain.bash,
        ]
        .map(str::to_owned)
        .to_vec(),
    );
    action.inputs.insert_file(ARCHIVE, archive)?;
    action.environment = owned([("PATH", &toolchain.path)]);
    action.outputs = vec![LAUNCHER.to_owned()];
    action.image = Image::Graphics;
    Ok(action)
}
