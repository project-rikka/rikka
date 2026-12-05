use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use rikka_archive::ArchiveWriter;
use sha2::{Digest, Sha256};
use windows_runtime::Runtimes;

pub(crate) use windows_test_server::{Response, Server};

pub(crate) const POINTER: &str = "/steamrt3/images/latest-container-runtime-depot.txt";

pub(crate) const ARCHIVE: &str = "SteamLinuxRuntime_sniper.tar.xz";

pub(crate) struct Scratch {
    pub(crate) folder: tempfile::TempDir,
    pub(crate) runtimes: Runtimes,
}

impl Scratch {
    pub(crate) fn new(server: &Server) -> Scratch {
        let folder = tempfile::tempdir().expect("scratch folder");
        let runtimes = Runtimes::new(
            folder.path().join("runtimes"),
            folder.path().join("downloads"),
        )
        .with_repository(server.url(""));
        Scratch { folder, runtimes }
    }
}

pub(crate) fn write_runtime(folder: &Path, version: &str, marker: &str) {
    fs::create_dir_all(folder.join(format!("sniper_platform_{version}/files")))
        .expect("runtime folders");
    fs::write(
        folder.join("VERSIONS.txt"),
        format!(
            "#Name\tVersion\t\tRuntime\tRuntime_Version\tComment\ndepot\t{version}\t\t\t# Overall version number\npressure-vessel\t0.20261110.0\t\t\t\nsniper\t{version}\tsniper\t{version}\t# sniper_platform_{version}/\n"
        ),
    )
    .expect("versions");
    fs::write(
        folder.join("toolmanifest.vdf"),
        "// Generated file, do not edit\n\"manifest\"\n{\n\t\"commandline\" \"/_v2-entry-point --verb=%verb% --\"\n\t\"filter_exclusive_priority\" \"4\"\n\t\"version\" \"2\"\n\t\"use_tool_subprocess_reaper\" \"1\"\n\t\"compatmanager_layer_name\" \"container-runtime\"\n}\n",
    )
    .expect("tool manifest");
    let entry_point = folder.join("_v2-entry-point");
    fs::write(&entry_point, "#!/bin/sh\n").expect("entry point");
    fs::set_permissions(&entry_point, fs::Permissions::from_mode(0o755)).expect("entry mode");
    fs::write(folder.join(marker), marker).expect("marker");
}

pub(crate) fn runtime_archive(scratch: &Scratch, version: &str, marker: &str) -> Vec<u8> {
    let build = scratch
        .folder
        .path()
        .join(format!("build-{version}-{marker}"));
    let tree = build.join("SteamLinuxRuntime_sniper");
    write_runtime(&tree, version, marker);
    let output = build.join(ARCHIVE);
    let mut writer = ArchiveWriter::create(&output).expect("archive created");
    writer
        .add_path_as(&tree, "SteamLinuxRuntime_sniper")
        .expect("tree added");
    writer.finish().expect("archive finished");
    fs::read(output).expect("archive is readable")
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut text, byte| {
            write!(text, "{byte:02x}").expect("hex digit");
            text
        })
}

pub(crate) fn publish(server: &Server, version: &str, bytes: Vec<u8>, digest: &str) {
    server.serve(POINTER, Response::ok(format!("{version}\n")));
    server.serve(
        &format!("/steamrt3/images/{version}/SHA256SUMS"),
        Response::ok(format!(
            "{} *BUILD_ID.txt\n{digest} *{ARCHIVE}\n",
            "1".repeat(64)
        )),
    );
    server.serve(
        &format!("/steamrt3/images/{version}/{ARCHIVE}"),
        Response::ok(bytes),
    );
}
