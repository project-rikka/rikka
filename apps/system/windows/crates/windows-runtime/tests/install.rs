use std::ffi::OsString;
use std::fs;

use windows_runtime::{Defect, Error, RuntimeId, Status};
use windows_vdf::Verb;

use crate::support::{ARCHIVE, Scratch, Server, publish, runtime_archive, sha256, write_runtime};

const FIRST: &str = "3.0.20261021.266025";

const SECOND: &str = "3.0.20261110.268881";

fn publish_built(server: &Server, scratch: &Scratch, version: &str, marker: &str) {
    let bytes = runtime_archive(scratch, version, marker);
    let digest = sha256(&bytes);
    publish(server, version, bytes, &digest);
}

#[test]
fn install_verifies_and_exposes_entry_point() {
    let server = Server::start();
    let scratch = Scratch::new(&server);
    publish_built(&server, &scratch, SECOND, "first");

    let installed = scratch
        .runtimes
        .install(RuntimeId::Sniper)
        .run()
        .expect("install succeeds");

    let path = scratch.runtimes.root().join("sniper");
    assert_eq!(installed.path, path);
    assert_eq!(installed.version.as_str(), SECOND);
    assert_eq!(
        installed.command(Verb::WaitForExitAndRun),
        [
            path.join("_v2-entry-point").into_os_string(),
            OsString::from("--verb=waitforexitandrun"),
            OsString::from("--"),
        ]
    );
    assert_eq!(
        installed.manifest.compatmanager_layer_name.as_deref(),
        Some("container-runtime")
    );
    assert_eq!(
        scratch
            .runtimes
            .status(RuntimeId::Sniper, Default::default())
            .expect("status loads"),
        Status::Current {
            installed: installed.version.clone()
        }
    );
    assert!(
        !scratch
            .folder
            .path()
            .join(format!("downloads/steamrt3-{SECOND}-{ARCHIVE}"))
            .exists()
    );
}

#[test]
fn update_swaps_tree_and_drops_old_one() {
    let server = Server::start();
    let scratch = Scratch::new(&server);
    publish_built(&server, &scratch, FIRST, "first");
    scratch
        .runtimes
        .install(RuntimeId::Sniper)
        .run()
        .expect("first install succeeds");
    publish_built(&server, &scratch, SECOND, "second");

    let status = scratch
        .runtimes
        .status(RuntimeId::Sniper, Default::default())
        .expect("status loads");
    let installed = scratch
        .runtimes
        .install(RuntimeId::Sniper)
        .run()
        .expect("update succeeds");

    assert!(matches!(status, Status::Outdated { installed, latest }
        if installed.as_str() == FIRST && latest.as_str() == SECOND));
    assert_eq!(installed.version.as_str(), SECOND);
    assert!(installed.path.join("second").is_file());
    assert!(!installed.path.join("first").exists());
    assert!(
        fs::read_dir(scratch.runtimes.root().join(".staging"))
            .expect("staging folder")
            .next()
            .is_none()
    );
}

#[test]
fn current_runtime_is_not_downloaded_again() {
    let server = Server::start();
    let scratch = Scratch::new(&server);
    publish_built(&server, &scratch, SECOND, "first");
    let install = || {
        scratch
            .runtimes
            .install(RuntimeId::Sniper)
            .run()
            .expect("install succeeds")
    };

    let first = install();
    let second = install();

    assert_eq!(first, second);
    assert_eq!(
        server.hits(&format!("/steamrt3/images/{SECOND}/{ARCHIVE}")),
        1
    );
}

#[test]
fn checksum_mismatch_keeps_installed_runtime() {
    let server = Server::start();
    let scratch = Scratch::new(&server);
    publish_built(&server, &scratch, FIRST, "first");
    scratch
        .runtimes
        .install(RuntimeId::Sniper)
        .run()
        .expect("first install succeeds");
    let bytes = runtime_archive(&scratch, SECOND, "second");
    publish(&server, SECOND, bytes, &"0".repeat(64));

    let result = scratch.runtimes.install(RuntimeId::Sniper).run();

    assert!(
        matches!(&result, Err(Error::Fetch { source, .. }) if matches!(source, rikka_net::Error::ChecksumMismatch { .. })),
        "{result:?}"
    );
    let kept = scratch
        .runtimes
        .installed(RuntimeId::Sniper)
        .expect("installed runtime loads")
        .expect("runtime kept");
    assert_eq!(kept.version.as_str(), FIRST);
    assert!(kept.path.join("first").is_file());
}

#[test]
fn archive_must_hold_announced_version() {
    let server = Server::start();
    let scratch = Scratch::new(&server);
    let bytes = runtime_archive(&scratch, FIRST, "first");
    let digest = sha256(&bytes);
    publish(&server, SECOND, bytes, &digest);

    let result = scratch.runtimes.install(RuntimeId::Sniper).run();

    assert!(
        matches!(&result, Err(Error::VersionMismatch { expected, found })
            if expected.as_str() == SECOND && found.as_str() == FIRST),
        "{result:?}"
    );
    assert_eq!(
        scratch
            .runtimes
            .installed(RuntimeId::Sniper)
            .expect("store reads"),
        None
    );
}

#[test]
fn remove_deletes_runtime() {
    let server = Server::start();
    let scratch = Scratch::new(&server);
    write_runtime(
        &scratch.runtimes.path(RuntimeId::SteamRt4),
        "4.0.1",
        "marker",
    );

    scratch
        .runtimes
        .remove(RuntimeId::SteamRt4)
        .expect("removal succeeds");

    assert_eq!(
        scratch
            .runtimes
            .installed(RuntimeId::SteamRt4)
            .expect("store reads"),
        None
    );
    assert!(matches!(
        scratch.runtimes.remove(RuntimeId::SteamRt4),
        Err(Error::NotInstalled(RuntimeId::SteamRt4))
    ));
}

#[test]
fn broken_runtime_is_reported() {
    let server = Server::start();
    let scratch = Scratch::new(&server);
    let path = scratch.runtimes.path(RuntimeId::Sniper);
    write_runtime(&path, FIRST, "marker");
    fs::remove_file(path.join("VERSIONS.txt")).expect("versions removed");

    let result = scratch.runtimes.installed(RuntimeId::Sniper);

    assert!(matches!(
        result,
        Err(Error::NotRuntime {
            defect: Defect::MissingVersions,
            ..
        })
    ));
}

#[test]
fn missing_runtime_reports_latest() {
    let server = Server::start();
    let scratch = Scratch::new(&server);
    publish_built(&server, &scratch, SECOND, "first");

    let status = scratch
        .runtimes
        .status(RuntimeId::Sniper, Default::default())
        .expect("status loads");

    assert!(matches!(status, Status::Missing { latest } if latest.as_str() == SECOND));
}
