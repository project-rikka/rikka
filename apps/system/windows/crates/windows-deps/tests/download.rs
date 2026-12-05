use std::fs;

use rikka_net::CancelToken;
use windows_deps::{Download, Error};

use crate::support::{Response, Scratch, Server, served};

const PAYLOAD: &[u8] = b"installer bytes";

#[test]
fn downloads_are_verified_and_reused() {
    let scratch = Scratch::new();
    let server = Server::start();
    let download = served(&server, "setup.exe", PAYLOAD.to_vec());
    assert_eq!(
        scratch.cache.cached(&download).expect("cache readable"),
        None
    );
    let path = scratch
        .cache
        .fetch(&download, &CancelToken::new(), |_| {})
        .expect("download succeeds");
    assert_eq!(path, scratch.cache.path_of(&download));
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some(format!("{}-setup.exe", download.sha256).as_str())
    );
    assert_eq!(fs::read(&path).expect("cached file"), PAYLOAD);
    scratch
        .cache
        .fetch(&download, &CancelToken::new(), |_| {})
        .expect("cached download");
    assert_eq!(server.hits("/files/setup.exe"), 1);
    assert_eq!(
        scratch.cache.cached(&download).expect("cache readable"),
        Some(path)
    );
}

#[test]
fn corrupted_cache_entries_are_fetched_again() {
    let scratch = Scratch::new();
    let server = Server::start();
    let download = served(&server, "setup.exe", PAYLOAD.to_vec());
    let path = scratch.cache.path_of(&download);
    fs::create_dir_all(path.parent().expect("cache folder")).expect("cache folder");
    fs::write(&path, b"installer BYTES").expect("corrupted entry");
    assert_eq!(
        scratch.cache.cached(&download).expect("cache readable"),
        None
    );
    scratch
        .cache
        .fetch(&download, &CancelToken::new(), |_| {})
        .expect("download succeeds");
    assert_eq!(fs::read(&path).expect("cached file"), PAYLOAD);
}

#[test]
fn mismatched_downloads_are_refused() {
    let scratch = Scratch::new();
    let server = Server::start();
    let download = served(&server, "setup.exe", PAYLOAD.to_vec());
    server.serve(
        "/files/setup.exe",
        Response::ok(b"tampered bytes!".to_vec()),
    );
    assert!(matches!(
        scratch.cache.fetch(&download, &CancelToken::new(), |_| {}),
        Err(Error::Fetch { .. })
    ));
    assert!(!scratch.cache.path_of(&download).exists());
}

#[test]
fn cancelled_downloads_stop() {
    let scratch = Scratch::new();
    let server = Server::start();
    let download: Download = served(&server, "setup.exe", PAYLOAD.to_vec());
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(
        scratch.cache.fetch(&download, &cancel, |_| {}),
        Err(Error::Cancelled)
    ));
    assert!(!scratch.cache.path_of(&download).exists());
}
