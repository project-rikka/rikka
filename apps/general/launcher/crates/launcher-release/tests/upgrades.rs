use launcher_release::{Asset, Upgrades, Version};
use rikka_net::CancelToken;

use crate::support::{Served, sha256, zip};

const ARCHIVE: &str = "rikka-launcher-0.5.0-windows-x86_64.zip";

fn version(text: &str) -> Version {
    text.parse().expect("version parses")
}

async fn staged(install: &std::path::Path) -> Upgrades {
    let archive = zip(&[
        ("rikka-launcher.exe", b"new launcher"),
        ("licenses/ffmpeg/LICENSE", b"new licence"),
    ]);
    let asset = Asset {
        name: ARCHIVE.to_owned(),
        sha256: sha256(&archive),
        size: archive.len() as u64,
    };
    let releases = Served::new()
        .file(&format!("/releases/download/v0.5.0/{ARCHIVE}"), archive)
        .start()
        .await;
    let upgrades =
        Upgrades::beside(&install.join("rikka-launcher.exe")).expect("the launcher has a folder");
    upgrades
        .stage(&releases, version("0.5.0"), &asset, CancelToken::new())
        .await
        .expect("the update stages");
    upgrades
}

#[tokio::test]
async fn applying_a_staged_update_replaces_the_installed_files() {
    let install = tempfile::tempdir().expect("temporary folder");
    std::fs::write(install.path().join("rikka-launcher.exe"), b"old launcher").expect("exe");
    std::fs::write(install.path().join("settings.txt"), b"kept").expect("other file");
    let upgrades = staged(install.path()).await;
    assert_eq!(upgrades.staged(), Some(version("0.5.0")));

    let applied = upgrades
        .apply(version("0.4.5"))
        .expect("the update applies");

    assert_eq!(applied, Some(version("0.5.0")));
    let read = |path: &str| std::fs::read(install.path().join(path)).expect("installed file");
    assert_eq!(read("rikka-launcher.exe"), b"new launcher");
    assert_eq!(read("licenses/ffmpeg/LICENSE"), b"new licence");
    assert_eq!(read("settings.txt"), b"kept");
    assert_eq!(upgrades.staged(), None);
    upgrades.clean();
    assert!(!install.path().join(".update/replaced").exists());
}

#[tokio::test]
async fn an_update_that_is_not_newer_is_discarded() {
    let install = tempfile::tempdir().expect("temporary folder");
    std::fs::write(
        install.path().join("rikka-launcher.exe"),
        b"running launcher",
    )
    .expect("exe");
    let upgrades = staged(install.path()).await;

    let applied = upgrades.apply(version("0.5.0")).expect("nothing applies");

    assert_eq!(applied, None);
    assert_eq!(upgrades.staged(), None);
    assert_eq!(
        std::fs::read(install.path().join("rikka-launcher.exe")).expect("exe"),
        b"running launcher"
    );
}
