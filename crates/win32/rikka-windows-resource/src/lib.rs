//! Gives a Windows executable its manifest and version, from the build script of its package.

use std::path::PathBuf;
use std::process::Command;

const MANIFEST: &str = include_str!("application.manifest.in");
const SCRIPT: &str = include_str!("resource.rc.in");
const SUITE: &str = "Rikka";
const VERSION: &str = "RIKKA_VERSION";
const DEVELOPMENT_VERSION: &str = "0.0.0";
const COMPILER: &str = "RIKKA_WINDRES";

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} is not set for the build script")]
    Environment(&'static str),
    #[error("version {0} is not MAJOR.MINOR.PATCH with parts Windows can record")]
    Version(String),
    #[error("failed to write {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("failed to run {compiler}: {source}")]
    Spawn {
        compiler: String,
        source: std::io::Error,
    },
    #[error("windres refused the resources of {0}")]
    Compile(String),
}

/// Links the manifest and version of `Rikka <product>` into the package's executable, which is
/// named after the package. Does nothing on other systems.
///
/// # Errors
///
/// Fails outside a build script, for a malformed `RIKKA_VERSION`, or when `RIKKA_WINDRES` fails.
pub fn embed(product: &str) -> Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed={VERSION}");
    if variable("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }
    let program = variable("CARGO_PKG_NAME")?;
    let file_name = format!("{program}.exe");
    let version = std::env::var(VERSION).unwrap_or_else(|_| DEVELOPMENT_VERSION.to_owned());
    let numbers = numbers(&version)?;
    let description = format!("{SUITE} {product}");
    let out = PathBuf::from(variable("OUT_DIR")?);

    let manifest = MANIFEST
        .replace("@DESCRIPTION@", &xml(&description))
        .replace(
            "@IDENTITY@",
            &format!("{SUITE}.{}", product.replace(' ', "")),
        )
        .replace("@VERSION@", &numbers.join("."));
    let script = SCRIPT
        .replace("@DESCRIPTION@", &quoted(&description))
        .replace("@FILE_NAME@", &quoted(&file_name))
        .replace("@INTERNAL_NAME@", &quoted(&program))
        .replace("@VERSION@", &version)
        .replace("@VERSION_COMMAS@", &numbers.join(","));
    let script_path = out.join(format!("{file_name}.rc"));
    write(out.join(format!("{file_name}.manifest")), &manifest)?;
    write(script_path.clone(), &script)?;

    let object = out.join(format!("{file_name}.res.o"));
    let compiler = variable(COMPILER)?;
    let compiled = Command::new(&compiler)
        .args(["--input-format=rc", "--output-format=coff"])
        .arg(format!("--include-dir={}", out.display()))
        .arg(format!("--input={}", script_path.display()))
        .arg(format!("--output={}", object.display()))
        .status()
        .map_err(|source| Error::Spawn { compiler, source })?;
    if !compiled.success() {
        return Err(Error::Compile(file_name));
    }
    println!("cargo::rustc-link-arg-bins={}", object.display());
    Ok(())
}

fn variable(name: &'static str) -> Result<String> {
    std::env::var(name).map_err(|_| Error::Environment(name))
}

fn write(path: PathBuf, contents: &str) -> Result<()> {
    std::fs::write(&path, contents).map_err(|source| Error::Write { path, source })
}

fn numbers(version: &str) -> Result<Vec<String>> {
    let parts: Vec<String> = version.split('.').map(str::to_owned).collect();
    if parts.len() != 3 || parts.iter().any(|part| part.parse::<u16>().is_err()) {
        return Err(Error::Version(version.to_owned()));
    }
    Ok(parts.into_iter().chain(["0".to_owned()]).collect())
}

fn quoted(text: &str) -> String {
    text.replace('"', "\"\"")
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
