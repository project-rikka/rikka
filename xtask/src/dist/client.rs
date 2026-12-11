use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::bazel::{self, Profile};
use crate::dist::build::FILE_PREFIX;
use crate::dist::elf::{self, GlibcVersion};
use crate::dist::windows::SYSTEM as WINDOWS;
use crate::release::Version;
use crate::shipped::{Program, named};
use crate::{host, minecraft, mirror, nix};

pub(crate) const MANIFEST: &str = "rikka-launcher.json";

const LINUX: &str = "linux-x86_64";

const MOD: &str = "//minecraft:rikka";

const LIBRARY: &str = "//sdk/native:versioned";

const NOTICES: &str = "//bazel/notices:rikka";

const NOTICES_FOLDER: &str = "/bazel/notices/rikka/";

const WINDOWS_NATIVES: &str = "//minecraft:windows_natives";

const PACKER: Program = named("//xtask/package:package", "package");

const NATIVES_PACKAGE: &str = "client-natives";

const NATIVES_TREE: &str = "natives";

const RUNTIME_LIBRARIES: &str = "runtime";

const LINUX_LIBRARY: &str = "lib/librikka.so.0";

const LINUX_LIBRARIES: &str = "lib";

const WINDOWS_LIBRARY: &str = "rikka.dll";

const STAGE: &str = ".stage";

const LIBRARY_MODE: u32 = 0o755;

const LOOKUP_FAILURES: [&str; 3] = ["not found", "undefined symbol", "version `"];

const GLIBC_LIBRARIES: &[&str] = &[
    "ld-linux-x86-64.so.2",
    "libanl.so.1",
    "libc.so.6",
    "libdl.so.2",
    "libm.so.6",
    "libmvec.so.1",
    "libpthread.so.0",
    "libresolv.so.2",
    "librt.so.1",
    "libutil.so.1",
];

#[derive(Serialize)]
struct Manifest {
    version: String,
    game: Game,
    client: Asset,
    platforms: BTreeMap<&'static str, Platform>,
}

#[derive(Serialize)]
struct Game {
    minecraft: String,
    fabric_loader: String,
    java: u32,
}

#[derive(Serialize)]
struct Asset {
    name: String,
    sha256: String,
    size: u64,
}

#[derive(Serialize)]
struct Platform {
    natives: Asset,
    library: &'static str,
    requires: Vec<Requirement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    launcher: Option<Asset>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Requirement {
    Glibc { version: String },
    Library { soname: String },
    Java { major: u32 },
}

pub(crate) fn client(
    workspace: &Path,
    version: Version,
    launcher: Option<&Path>,
    out: &Path,
) -> Result<Vec<PathBuf>> {
    let game = minecraft::pinned(workspace)?;
    let settings = [bazel::version_setting(version)];
    let built = bazel::build_with(workspace, Profile::Dist, &settings, [MOD, LIBRARY, NOTICES])?;
    let windows = bazel::build_with(workspace, Profile::Windows, &settings, [WINDOWS_NATIVES])?;
    let tools = bazel::build(workspace, Profile::Dev, [PACKER.target])?;
    let natives = natives_package(workspace)?;
    let runtime = natives.join(RUNTIME_LIBRARIES);

    let stage = out.join(STAGE);
    host::reset_dir(&stage)?;
    mirror::mirror(&natives.join(NATIVES_TREE), &stage, &[])?;
    let library = stage.join(LINUX_LIBRARY);
    host::copy(built.only(LIBRARY)?, &library)?;
    host::set_mode(&library, LIBRARY_MODE)?;
    host::run(
        Command::new(host::require("patchelf")?)
            .args(["--set-rpath", "$ORIGIN"])
            .arg(&library),
    )?;
    for output in built.files(NOTICES)? {
        let file = &output.path;
        let entry = file
            .to_str()
            .and_then(|path| path.split_once(NOTICES_FOLDER))
            .map(|(_, entry)| entry)
            .with_context(|| format!("{} lies outside {NOTICES_FOLDER}", file.display()))?;
        host::copy(file, &stage.join(entry))?;
    }
    let mut requires = linux_requirements(&stage.join(LINUX_LIBRARIES))?;
    check_runtime(&stage.join(LINUX_LIBRARIES), &runtime, &requires)?;
    requires.push(Requirement::Java { major: game.java });

    let jar = out.join(format!("{FILE_PREFIX}client-{version}.jar"));
    host::copy(built.only(MOD)?, &jar)?;
    let linux_natives = out.join(natives_name(version, LINUX));
    host::run(
        host::clean_command(tools.program(&PACKER)?)
            .arg("--output")
            .arg(&linux_natives)
            .arg("--tree")
            .arg(format!("{}=", stage.display())),
    )?;
    host::remove(&stage)?;
    let windows_natives = out.join(natives_name(version, WINDOWS));
    host::copy(windows.only(WINDOWS_NATIVES)?, &windows_natives)?;

    let manifest = Manifest {
        version: version.to_string(),
        game: Game {
            minecraft: game.minecraft,
            fabric_loader: game.fabric_loader,
            java: game.java,
        },
        client: Asset::of(&jar)?,
        platforms: BTreeMap::from([
            (
                LINUX,
                Platform {
                    natives: Asset::of(&linux_natives)?,
                    library: LINUX_LIBRARY,
                    requires,
                    launcher: None,
                },
            ),
            (
                WINDOWS,
                Platform {
                    natives: Asset::of(&windows_natives)?,
                    library: WINDOWS_LIBRARY,
                    requires: vec![Requirement::Java { major: game.java }],
                    launcher: launcher.map(Asset::of).transpose()?,
                },
            ),
        ]),
    };
    let manifest_path = out.join(MANIFEST);
    host::write(
        &manifest_path,
        format!("{}\n", serde_json::to_string_pretty(&manifest)?),
    )?;
    println!("packed Rikka Client {version} into {}", out.display());
    Ok(vec![jar, linux_natives, windows_natives, manifest_path])
}

fn natives_name(version: Version, system: &str) -> String {
    format!("{FILE_PREFIX}client-natives-{version}-{system}.zip")
}

fn natives_package(workspace: &Path) -> Result<PathBuf> {
    let printed = host::output(
        nix::command()?
            .args(["build", "--no-link", "--print-out-paths"])
            .arg(format!(
                "git+file://{}#{NATIVES_PACKAGE}",
                workspace.display()
            ))
            .stderr(Stdio::inherit()),
    )?;
    match printed.lines().collect::<Vec<_>>().as_slice() {
        [path] => Ok(PathBuf::from(path)),
        _ => bail!("nix built {printed:?} for {NATIVES_PACKAGE}, not one path"),
    }
}

fn shared_objects(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut objects = std::fs::read_dir(folder)
        .with_context(|| format!("failed to list {}", folder.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("failed to list {}", folder.display()))?;
    objects.sort();
    Ok(objects)
}

fn linux_requirements(libraries: &Path) -> Result<Vec<Requirement>> {
    let objects = shared_objects(libraries)?;
    let bundled: BTreeSet<String> = objects
        .iter()
        .filter_map(|object| Some(object.file_name()?.to_str()?.to_owned()))
        .collect();
    let mut needed = BTreeSet::new();
    let mut glibc: Option<GlibcVersion> = None;
    for object in &objects {
        let linked = elf::linked(object)?;
        needed.extend(linked.needed);
        glibc = glibc.max(linked.glibc);
    }
    let glibc = glibc.context("the Linux natives require no glibc version, so none was read")?;
    let mut requires = vec![Requirement::Glibc {
        version: glibc.to_string(),
    }];
    requires.extend(
        needed
            .into_iter()
            .filter(|soname| {
                !bundled.contains(soname) && !GLIBC_LIBRARIES.contains(&soname.as_str())
            })
            .map(|soname| Requirement::Library { soname }),
    );
    Ok(requires)
}

fn check_runtime(libraries: &Path, runtime: &Path, requires: &[Requirement]) -> Result<()> {
    let missing: Vec<&str> = requires
        .iter()
        .filter_map(|requirement| match requirement {
            Requirement::Library { soname } if !runtime.join(soname).exists() => {
                Some(soname.as_str())
            }
            _ => None,
        })
        .collect();
    if !missing.is_empty() {
        bail!(
            "the launcher's runtime in {} lacks what the Linux natives link: {}",
            runtime.display(),
            missing.join(", ")
        );
    }
    let ldd = host::require("ldd")?;
    let mut failures = Vec::new();
    for object in shared_objects(libraries)? {
        let resolved = host::output(
            host::clean_command(&ldd)
                .arg("-r")
                .arg(&object)
                .env("LD_LIBRARY_PATH", runtime),
        )?;
        failures.extend(
            resolved
                .lines()
                .filter(|line| LOOKUP_FAILURES.iter().any(|failure| line.contains(failure)))
                .map(|line| format!("{}: {}", object.display(), line.trim())),
        );
    }
    if !failures.is_empty() {
        bail!(
            "the Linux natives do not resolve against the launcher's runtime:\n  {}",
            failures.join("\n  ")
        );
    }
    Ok(())
}

impl Asset {
    fn of(path: &Path) -> Result<Asset> {
        let bytes =
            std::fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .with_context(|| format!("{} has no UTF-8 file name", path.display()))?
            .to_owned();
        Ok(Asset {
            name,
            sha256: rikka_types::hex::encode(Sha256::digest(&bytes)),
            size: u64::try_from(bytes.len())?,
        })
    }
}
