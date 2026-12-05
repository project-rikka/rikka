use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use rikka_net::CancelToken;
use windows_runner::{Defect, Error, Family, InstallProgress, Release, Version};

use crate::support::{
    Algorithm, Response, Scratch, Server, archive, catalog, digest, listing, write_tool,
};

const GE_PAGE: &str = "/repos/GloriousEggroll/proton-ge-custom/releases?per_page=30&page=1";

const TAG: &str = "GE-Proton11-16";

const ASSET: &str = "GE-Proton11-16-x86_64.tar.gz";

const CHECKSUM: &str = "GE-Proton11-16-x86_64.sha512sum";

fn built_archive(scratch: &Scratch, folders: &[&str]) -> Vec<u8> {
    let build = scratch.folder.path().join("build");
    let paths: Vec<_> = folders.iter().map(|folder| build.join(folder)).collect();
    for path in &paths {
        write_tool(path, Some(TAG), 4_183_110);
    }
    let output = scratch.folder.path().join(ASSET);
    archive(
        &output,
        &paths.iter().map(|path| path.as_path()).collect::<Vec<_>>(),
    );
    fs::read(&output).expect("archive is readable")
}

fn serve_release(server: &Server, bytes: Vec<u8>, sha512: Option<&str>, digest: Option<String>) {
    let mut assets = vec![(ASSET, digest)];
    if let Some(sha512) = sha512 {
        assets.push((CHECKSUM, None));
        server.serve(
            &format!("/download/{TAG}/{CHECKSUM}"),
            Response::ok(format!("{sha512}  {ASSET}\n")),
        );
    }
    server.serve(
        GE_PAGE,
        Response::ok(listing(server.origin(), TAG, &assets)),
    );
    server.serve(&format!("/download/{TAG}/{ASSET}"), Response::ok(bytes));
}

fn release(server: &Server) -> Release {
    catalog(server)
        .releases(Family::GeProton, 1)
        .expect("listing loads")
        .releases
        .remove(0)
}

fn archive_digest(scratch: &Scratch, algorithm: Algorithm) -> String {
    digest(&scratch.folder.path().join(ASSET), algorithm)
}

fn store_is_empty(scratch: &Scratch) -> bool {
    scratch
        .runners
        .list()
        .expect("store lists")
        .runners
        .is_empty()
}

#[test]
fn install_verifies_checksum_file_and_places_tool() {
    let server = Server::start();
    let scratch = Scratch::new();
    let bytes = built_archive(&scratch, &["GE-Proton11-16-x86_64"]);
    let sha512 = archive_digest(&scratch, Algorithm::Sha512);
    serve_release(&server, bytes, Some(&sha512), None);
    let release = release(&server);
    let seen = Arc::new(Mutex::new((false, false)));
    let recorder = Arc::clone(&seen);

    let runner = scratch
        .runners
        .install(&catalog(&server), &release)
        .on_progress(move |progress| {
            let mut seen = recorder.lock().expect("progress lock");
            match progress {
                InstallProgress::Downloading(_) => seen.0 = true,
                InstallProgress::Extracting { .. } => seen.1 = true,
            }
        })
        .run()
        .expect("install succeeds");

    assert_eq!(runner.name, "GE-Proton11-16-x86_64");
    let identity = runner.identity.as_ref().expect("identified");
    assert_eq!(identity.family, Family::GeProton);
    assert_eq!(identity.version, Version::new("11-16"));
    assert!(runner.proton().is_file());
    assert_eq!(*seen.lock().expect("progress lock"), (true, true));
    assert!(!scratch.folder.path().join("downloads").join(ASSET).exists());
    assert!(
        fs::read_dir(scratch.runners.root().join(".staging"))
            .expect("staging folder")
            .next()
            .is_none()
    );
}

#[test]
fn install_rejects_checksum_mismatch() {
    let server = Server::start();
    let scratch = Scratch::new();
    let bytes = built_archive(&scratch, &["GE-Proton11-16-x86_64"]);
    serve_release(&server, bytes, Some(&"0".repeat(128)), None);
    let release = release(&server);

    let result = scratch.runners.install(&catalog(&server), &release).run();

    assert!(
        matches!(&result, Err(Error::Fetch { source, .. }) if matches!(source, rikka_net::Error::ChecksumMismatch { .. })),
        "{result:?}"
    );
    assert!(store_is_empty(&scratch));
}

#[test]
fn digest_verifies_without_checksum_file() {
    let server = Server::start();
    let scratch = Scratch::new();
    let bytes = built_archive(&scratch, &["GE-Proton11-16-x86_64"]);
    let sha256 = archive_digest(&scratch, Algorithm::Sha256);
    serve_release(&server, bytes, None, Some(format!("sha256:{sha256}")));
    let release = release(&server);

    let runner = scratch
        .runners
        .install(&catalog(&server), &release)
        .run()
        .expect("install succeeds");

    assert_eq!(runner.name, "GE-Proton11-16-x86_64");
}

#[test]
fn unverified_release_needs_consent() {
    let server = Server::start();
    let scratch = Scratch::new();
    let bytes = built_archive(&scratch, &["GE-Proton11-16-x86_64"]);
    serve_release(&server, bytes, None, None);
    let release = release(&server);
    let catalog = catalog(&server);

    let refused = scratch.runners.install(&catalog, &release).run();
    assert!(matches!(refused, Err(Error::Unverified { tag }) if tag == TAG));
    assert_eq!(server.hits(&format!("/download/{TAG}/{ASSET}")), 0);

    let runner = scratch
        .runners
        .install(&catalog, &release)
        .accept_unverified()
        .run()
        .expect("accepted install succeeds");
    assert_eq!(runner.name, "GE-Proton11-16-x86_64");
}

#[test]
fn archives_without_one_tool_folder_are_rejected() {
    let cases: [(&[&str], Defect); 2] = [
        (&["GE-Proton11-16-x86_64", "extra"], Defect::TopLevel(2)),
        (&["GE-Proton11-16-x86_64"], Defect::MissingManifest),
    ];

    for (folders, expected) in cases {
        let server = Server::start();
        let scratch = Scratch::new();
        if expected == Defect::MissingManifest {
            let tool = scratch.folder.path().join("build").join(folders[0]);
            write_tool(&tool, Some(TAG), 4_183_110);
            fs::remove_file(tool.join("toolmanifest.vdf")).expect("manifest removed");
            archive(&scratch.folder.path().join(ASSET), &[tool.as_path()]);
        } else {
            built_archive(&scratch, folders);
        }
        let path = scratch.folder.path().join(ASSET);
        let bytes = fs::read(&path).expect("archive is readable");
        serve_release(
            &server,
            bytes,
            None,
            Some(format!("sha256:{}", digest(&path, Algorithm::Sha256))),
        );

        let result = scratch
            .runners
            .install(&catalog(&server), &release(&server))
            .run();

        match result {
            Err(Error::NotTool { defect, .. }) => assert_eq!(defect, expected),
            other => panic!("{expected:?} expected, got {other:?}"),
        }
        assert!(store_is_empty(&scratch));
    }
}

#[test]
fn installed_release_is_not_downloaded_again() {
    let server = Server::start();
    let scratch = Scratch::new();
    let bytes = built_archive(&scratch, &["GE-Proton11-16-x86_64"]);
    let sha512 = archive_digest(&scratch, Algorithm::Sha512);
    serve_release(&server, bytes, Some(&sha512), None);
    let release = release(&server);
    let catalog = catalog(&server);
    scratch
        .runners
        .install(&catalog, &release)
        .run()
        .expect("first install succeeds");

    let again = scratch.runners.install(&catalog, &release).run();

    assert!(matches!(again, Err(Error::AlreadyInstalled(name)) if name == "GE-Proton11-16-x86_64"));
    assert_eq!(server.hits(&format!("/download/{TAG}/{ASSET}")), 1);
}

#[test]
fn cancelled_install_leaves_nothing() {
    let server = Server::start();
    let scratch = Scratch::new();
    let bytes = built_archive(&scratch, &["GE-Proton11-16-x86_64"]);
    let sha256 = archive_digest(&scratch, Algorithm::Sha256);
    serve_release(&server, bytes, None, Some(format!("sha256:{sha256}")));
    let release = release(&server);
    let cancel = CancelToken::default();
    cancel.cancel();

    let result = scratch
        .runners
        .install(&catalog(&server), &release)
        .cancel_token(cancel)
        .run();

    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(store_is_empty(&scratch));
    assert!(!Path::new(&scratch.folder.path().join("runners/GE-Proton11-16-x86_64")).exists());
}
