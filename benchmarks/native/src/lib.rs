use std::path::{Path, PathBuf};
use std::process::Command;

use cc::Build;

mod bui;
mod freetype;

pub use bui::bui;
pub use freetype::freetype;

pub fn yoga() {
    let root = archive("YOGA");
    let mut build = cpp("c++20");
    build
        .flags(["-fno-exceptions", "-fno-rtti"])
        .include(&root)
        .files(sources(&root.join("yoga"), "cpp"));
    build.compile("yoga");
}

pub fn harfbuzz() {
    let root = archive("HARFBUZZ").join("src");
    let mut build = cpp("c++11");
    build
        .flags(["-fno-exceptions", "-fno-rtti", "-fno-threadsafe-statics"])
        .define("HAVE_PTHREAD", None)
        .include(&root)
        .file(root.join("harfbuzz.cc"));
    build.compile("harfbuzz");
}

pub fn box3d(glue: &str) {
    let root = archive("BOX3D");
    let mut build = c("c17");
    build
        .include(root.join("include"))
        .file(watched(glue))
        .files(sources(&root.join("src"), "c"));
    build.compile("bench_box3d");
}

pub fn bullet(glue: &str) {
    let root = archive("BULLET").join("src");
    let mut build = cpp("c++17");
    build
        .include(&root)
        .file(watched(glue))
        .files(sources_beside(&root.join("LinearMath"), "cpp"))
        .files(sources(&root.join("BulletCollision"), "cpp"))
        .files(sources(&root.join("BulletDynamics"), "cpp"));
    build.compile("bench_bullet");
}

pub fn jolt(glue: &str) {
    let root = archive("JOLT");
    let library = root.join("Jolt");
    let mut build = cpp("c++17");
    build
        .flags(["-fno-exceptions", "-fno-rtti"])
        .define("JPH_OBJECT_LAYER_BITS", "32")
        .include(&root)
        .file(watched(glue))
        .files(sources(&library, "cpp").into_iter().filter(|source| {
            let inside = source.strip_prefix(&library).unwrap_or(source);
            !inside.starts_with("Shaders")
                && !(inside.starts_with("Compute") && inside.components().count() > 2)
        }));
    build.compile("bench_jolt");
}

fn archive(name: &str) -> PathBuf {
    let variable = format!("RIKKA_ARCHIVE_{name}");
    println!("cargo::rerun-if-env-changed={variable}");
    match std::env::var_os(&variable) {
        Some(folder) => folder.into(),
        None => {
            panic!("{variable} is not set; build with `cargo rikka`, which unpacks the archive")
        }
    }
}

fn watched(path: &str) -> &str {
    println!("cargo::rerun-if-changed={path}");
    path
}

fn quiet() -> Build {
    let mut build = Build::new();
    build.warnings(false).flag("-w");
    build
}

fn c(standard: &str) -> Build {
    let mut build = quiet();
    build.std(standard);
    build
}

fn cpp(standard: &str) -> Build {
    let mut build = quiet();
    build.cpp(true).std(standard);
    build
}

fn sources_beside(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", folder.display()))
        .map(|entry| entry.expect("an archive's entry is read").path())
        .filter(|path| path.extension().is_some_and(|found| found == extension))
        .collect();
    found.sort();
    found
}

fn sources(folder: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = sources_beside(folder, extension);
    let mut folders: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", folder.display()))
        .map(|entry| entry.expect("an archive's entry is read").path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    for folder in folders {
        found.extend(sources(&folder, extension));
    }
    found
}

fn run(command: &mut Command) {
    let status = command
        .status()
        .unwrap_or_else(|error| panic!("failed to run {command:?}: {error}"));
    assert!(status.success(), "{command:?} failed");
}
