use launcher_release::{Build, Clients, Error, Requirement, Updater, Version};
use rikka_net::CancelToken;

use crate::support::{Release, Served, host, runtime, unreachable, zip};

fn version(text: &str) -> Version {
    text.parse().expect("version parses")
}

#[tokio::test]
async fn prepare_installs_the_latest_release_and_remembers_it() {
    let root = tempfile::tempdir().expect("temporary folder");
    let runtime = runtime();
    let release = Release::new("0.5.0");
    let updater = Updater::new(
        release.serve(Served::new(), true).start().await,
        Clients::new(root.path()),
    );

    let client = updater
        .prepare(&host(runtime.path()), CancelToken::new(), |_| {})
        .await
        .expect("the client installs");

    assert_eq!(client.build, Build::Release(version("0.5.0")));
    assert_eq!(client.game.minecraft, "26.2");
    assert_eq!(std::fs::read(&client.jar).expect("jar"), release.jar);
    assert_eq!(std::fs::read(&client.library).expect("library"), b"0.5.0");
    assert_eq!(
        updater
            .clients()
            .remembered()
            .map(|manifest| manifest.version),
        Some(version("0.5.0"))
    );
}

#[tokio::test]
async fn a_download_that_fails_its_checksum_installs_nothing() {
    let root = tempfile::tempdir().expect("temporary folder");
    let runtime = runtime();
    let release = Release::new("0.5.0");
    let tampered = Release {
        jar: b"tampered".to_vec(),
        ..Release::new("0.5.0")
    };
    let manifest = launcher_release::Manifest::from_json(
        &serde_json::to_vec(&release.manifest()).expect("manifest serializes"),
    )
    .expect("manifest parses");
    let updater = Updater::new(
        tampered.serve(Served::new(), false).start().await,
        Clients::new(root.path()),
    );

    let adopted = updater
        .adopt(&manifest, &host(runtime.path()), CancelToken::new(), |_| {})
        .await;

    assert!(
        matches!(adopted, Err(Error::Download { .. })),
        "{adopted:?}"
    );
    assert!(updater.clients().installed().expect("listing").is_empty());
}

#[tokio::test]
async fn offline_play_falls_back_to_the_installed_client() {
    let root = tempfile::tempdir().expect("temporary folder");
    let runtime = runtime();
    let release = Release::new("0.5.0");
    let online = Updater::new(
        release.serve(Served::new(), true).start().await,
        Clients::new(root.path()),
    );
    online
        .prepare(&host(runtime.path()), CancelToken::new(), |_| {})
        .await
        .expect("the client installs");

    let offline = Updater::new(unreachable(), Clients::new(root.path()));
    let client = offline
        .prepare(&host(runtime.path()), CancelToken::new(), |_| {})
        .await
        .expect("the installed client is used");

    assert_eq!(client.version(), Some(version("0.5.0")));
}

#[tokio::test]
async fn a_release_this_system_cannot_run_keeps_the_installed_client() {
    let root = tempfile::tempdir().expect("temporary folder");
    let runtime = runtime();
    let first = Release::new("0.5.0");
    Updater::new(
        first.serve(Served::new(), true).start().await,
        Clients::new(root.path()),
    )
    .prepare(&host(runtime.path()), CancelToken::new(), |_| {})
    .await
    .expect("the first client installs");

    let newer = Release {
        requires: serde_json::json!([{"kind": "glibc", "version": "2.99"}]),
        ..Release::new("0.6.0")
    };
    let updater = Updater::new(
        newer.serve(Served::new(), true).start().await,
        Clients::new(root.path()),
    );
    let client = updater
        .prepare(&host(runtime.path()), CancelToken::new(), |_| {})
        .await
        .expect("the installed client is kept");

    assert_eq!(client.version(), Some(version("0.5.0")));
    assert_eq!(updater.clients().installed().expect("listing").len(), 1);
}

#[tokio::test]
async fn a_release_this_system_cannot_run_says_what_it_lacks() {
    let root = tempfile::tempdir().expect("temporary folder");
    let runtime = runtime();
    let blocked = Release {
        requires: serde_json::json!([
            {"kind": "glibc", "version": "2.43"},
            {"kind": "java", "major": 26}
        ]),
        ..Release::new("0.6.0")
    };
    let updater = Updater::new(
        blocked.serve(Served::new(), true).start().await,
        Clients::new(root.path()),
    );

    let prepared = updater
        .prepare(&host(runtime.path()), CancelToken::new(), |_| {})
        .await;

    match prepared {
        Err(Error::Unmet {
            version: found,
            unmet,
        }) => {
            assert_eq!(found, version("0.6.0"));
            assert_eq!(unmet, [Requirement::Java { major: 26 }]);
        }
        other => panic!("expected the unmet Java requirement, got {other:?}"),
    }
}

#[tokio::test]
async fn natives_that_escape_their_folder_are_refused() {
    let root = tempfile::tempdir().expect("temporary folder");
    let runtime = runtime();
    let hostile = Release {
        natives: zip(&[
            ("lib/librikka.so.0", b"library"),
            ("../../outside", b"escaped"),
        ]),
        ..Release::new("0.5.0")
    };
    let updater = Updater::new(
        hostile.serve(Served::new(), true).start().await,
        Clients::new(root.path().join("clients")),
    );

    let prepared = updater
        .prepare(&host(runtime.path()), CancelToken::new(), |_| {})
        .await;

    assert!(
        matches!(prepared, Err(Error::UnsafeEntry { .. })),
        "{prepared:?}"
    );
    assert!(!root.path().join("outside").exists());
    assert!(updater.clients().installed().expect("listing").is_empty());
}
