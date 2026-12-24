use std::path::Path;

use anyhow::{Result, ensure};

use crate::{builder, host, web};

const PROGRAM: &str = "modeler-bodies";

const TARGET: &str = "apps/general/modeler/crates/modeler-bodies/bodies";

const SCRATCH: &str = "target/xtask/bodies";

const SAMPLES: [(&str, &str, &str); 2] = [
    (
        "female.vrm",
        "https://raw.githubusercontent.com/madjin/vrm-samples/master/vroid/beta/HairSample_Female.vrm",
        "adfd242317aaabc773f31f7fff7b013979fbb5baa47e97427a78913d9cb4e979",
    ),
    (
        "male.vrm",
        "https://raw.githubusercontent.com/madjin/vrm-samples/master/vroid/beta/HairSample_Male.vrm",
        "7aeca142dabbc26ba0f5b9c998c8f3cb6df341287d67788427ac837223785a3f",
    ),
];

pub(crate) fn run(workspace: &Path) -> Result<()> {
    let scratch = workspace.join(SCRATCH);
    host::reset_dir(&scratch)?;
    let mut paths = Vec::new();
    for (name, url, sha256) in SAMPLES {
        let path = scratch.join(name);
        host::write(&path, web::bytes(url)?)?;
        let actual = host::sha256_file(&path)?;
        ensure!(actual == sha256, "{url} changed: {actual}");
        paths.push(path);
    }
    paths.push(workspace.join(TARGET));
    let arguments: Vec<&Path> = paths.iter().map(AsRef::as_ref).collect();
    builder::run(workspace, PROGRAM, &arguments)
}
