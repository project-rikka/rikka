use std::error::Error;
use std::path::PathBuf;

const DEFINITIONS: &str = "proto";
const ENTRIES: [&str; 2] = [
    "rikka/protocol/engine.proto",
    "rikka/protocol/surface.proto",
];
const PACKAGE: &str = "rikka.engine";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed={DEFINITIONS}");
    let modules = protox::compile(ENTRIES, [DEFINITIONS])?
        .file
        .into_iter()
        .map(|file| {
            (
                prost_build::Module::from_protobuf_package_name(PACKAGE),
                file,
            )
        })
        .collect();
    let code = prost_build::Config::new()
        .disable_comments(["."])
        .generate(modules)?
        .into_values()
        .next()
        .ok_or("the engine protocol is empty")?;
    std::fs::write(
        PathBuf::from(std::env::var("OUT_DIR")?).join("messages.rs"),
        code,
    )?;
    Ok(())
}
