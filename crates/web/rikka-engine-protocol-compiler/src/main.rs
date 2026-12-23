use std::error::Error;
use std::ffi::OsString;
use std::path::PathBuf;

const ENTRIES: [&str; 2] = [
    "rikka/protocol/engine.proto",
    "rikka/protocol/surface.proto",
];
const PACKAGE: &str = "rikka.engine";

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args_os().skip(1);
    let entry = path(arguments.next(), "the engine protocol")?;
    let output = path(arguments.next(), "the output file")?;
    let root = entry
        .ancestors()
        .nth(ENTRIES[0].split('/').count())
        .ok_or("the engine protocol lies outside its package")?;

    let descriptors = protox::compile(ENTRIES, [root])?;
    let modules = descriptors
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
    std::fs::write(output, code)?;
    Ok(())
}

fn path(argument: Option<OsString>, what: &str) -> Result<PathBuf, String> {
    argument
        .map(PathBuf::from)
        .ok_or_else(|| format!("missing the path of {what}"))
}
