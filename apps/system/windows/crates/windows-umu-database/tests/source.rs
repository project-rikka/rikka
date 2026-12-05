use std::time::Duration;

use windows_test_server::{Response, Server};
use windows_umu_database::{Error, Source, Status};

use crate::support::{self, DATABASE};

const ETAG: &str = "\"first\"";

fn serving(body: Vec<u8>, etag: &str) -> Server {
    let server = Server::start();
    server.serve_tagged(DATABASE, body, etag);
    server
}

fn source(folder: &tempfile::TempDir, server: &Server) -> Source {
    Source::at(folder.path().join("windows").join("umu-database.csv"))
        .with_url(server.url(DATABASE).to_string())
}

#[test]
fn first_refresh_downloads_and_caches() {
    let folder = tempfile::tempdir().expect("temp folder");
    let server = serving(support::fixture(), ETAG);
    let source = source(&folder, &server);
    assert!(source.cached().expect("readable").is_none());
    let synced = source.refresh().expect("downloads");
    assert!(matches!(synced.status, Status::Updated));
    assert_eq!(synced.database.len(), 70);
    assert_eq!(
        source.cached().expect("readable").expect("cached").len(),
        70
    );
    assert_eq!(server.hits(DATABASE), 1);
    assert_eq!(server.requests(DATABASE)[0].header("if-none-match"), None);
}

#[test]
fn recent_cache_makes_no_request() {
    let folder = tempfile::tempdir().expect("temp folder");
    let server = serving(support::fixture(), ETAG);
    let source = source(&folder, &server);
    source.refresh().expect("downloads");
    let synced = source.refresh().expect("cached");
    assert!(matches!(synced.status, Status::Current));
    assert_eq!(server.hits(DATABASE), 1);
}

#[test]
fn stale_cache_is_revalidated_with_its_etag() {
    let folder = tempfile::tempdir().expect("temp folder");
    let server = serving(support::fixture(), ETAG);
    let source = source(&folder, &server).with_refresh_interval(Duration::ZERO);
    source.refresh().expect("downloads");
    let synced = source.refresh().expect("revalidates");
    assert!(matches!(synced.status, Status::NotModified));
    assert_eq!(synced.database.len(), 70);
    let requests = server.requests(DATABASE);
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].header("if-none-match"), Some(ETAG));
}

#[test]
fn changed_upstream_replaces_the_cache() {
    let folder = tempfile::tempdir().expect("temp folder");
    let server = serving(support::fixture(), ETAG);
    let source = source(&folder, &server).with_refresh_interval(Duration::ZERO);
    source.refresh().expect("downloads");
    let mut changed = support::fixture();
    changed.extend_from_slice(b"Newest Game,gog,5,umu-5,,,\n");
    server.serve_tagged(DATABASE, changed, "\"second\"");
    let synced = source.refresh().expect("updates");
    assert!(matches!(synced.status, Status::Updated));
    assert_eq!(synced.database.len(), 71);
    assert_eq!(
        source.cached().expect("readable").expect("cached").len(),
        71
    );
}

#[test]
fn failed_refresh_serves_the_cached_copy() {
    let folder = tempfile::tempdir().expect("temp folder");
    let server = serving(support::fixture(), ETAG);
    let source = source(&folder, &server).with_refresh_interval(Duration::ZERO);
    source.refresh().expect("downloads");
    server.serve(DATABASE, Response::status(500));
    let synced = source.refresh().expect("falls back");
    assert!(matches!(synced.status, Status::Stale(Error::Download(_))));
    assert_eq!(synced.database.len(), 70);
}

#[test]
fn unusable_download_keeps_the_cached_copy() {
    let folder = tempfile::tempdir().expect("temp folder");
    let server = serving(support::fixture(), ETAG);
    let source = source(&folder, &server).with_refresh_interval(Duration::ZERO);
    source.refresh().expect("downloads");
    server.serve_tagged(DATABASE, "<html>maintenance</html>", "\"second\"");
    let synced = source.refresh().expect("falls back");
    assert!(matches!(
        synced.status,
        Status::Stale(Error::MissingColumn(_))
    ));
    assert_eq!(
        source.cached().expect("readable").expect("cached").len(),
        70
    );
}

#[test]
fn failure_without_cache_is_an_error() {
    let folder = tempfile::tempdir().expect("temp folder");
    let server = serving(support::fixture(), ETAG);
    server.serve(DATABASE, Response::status(500));
    let error = source(&folder, &server)
        .refresh()
        .expect_err("nothing to serve");
    assert!(matches!(error, Error::Download(_)), "{error:?}");
}

#[test]
fn corrupt_cache_counts_as_missing() {
    let folder = tempfile::tempdir().expect("temp folder");
    let server = serving(support::fixture(), ETAG);
    let source = source(&folder, &server);
    let path = folder.path().join("windows").join("umu-database.csv");
    std::fs::create_dir_all(path.parent().expect("has parent")).expect("folder is made");
    std::fs::write(&path, b"garbage").expect("cache is written");
    assert!(source.cached().expect("readable").is_none());
    let synced = source.refresh().expect("downloads");
    assert!(matches!(synced.status, Status::Updated));
    assert_eq!(
        source.cached().expect("readable").expect("cached").len(),
        70
    );
}
