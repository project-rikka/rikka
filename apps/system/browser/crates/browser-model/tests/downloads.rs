use std::path::{Path, PathBuf};

use browser_model::{DownloadKey, DownloadPhase, Downloads, ProfileKey};
use rikka_web::{Download, DownloadState};

fn download(id: &str, path: Option<&Path>, received: u64, state: DownloadState) -> Download {
    Download {
        id: id.to_owned(),
        session: None,
        state,
        uri: "https://example.com/report.pdf".to_owned(),
        path: path.map(Path::to_owned),
        mime_type: "application/pdf".to_owned(),
        received,
        total: Some(100),
        can_resume: false,
        dangerous: false,
        private: true,
    }
}

fn begun(downloads: &mut Downloads, id: &str) -> DownloadKey {
    let started = download(id, None, 0, DownloadState::Running);
    downloads.begin(ProfileKey::Private, &started, None);
    downloads.follow(&started).expect("a known download").item
}

#[test]
fn a_download_takes_its_name_once_its_place_is_known() {
    let mut downloads = Downloads::default();
    let key = begun(&mut downloads, "a");
    let waiting = downloads.item(key).expect("the download");
    assert_eq!(
        (waiting.state, waiting.name.as_str()),
        (DownloadPhase::Choosing, "report.pdf")
    );
    let chosen = PathBuf::from("/downloads/report (1).pdf");
    downloads.follow(&download("a", Some(&chosen), 10, DownloadState::Running));
    let running = downloads.item(key).expect("the download");
    assert_eq!(
        (running.state, running.name.as_str()),
        (DownloadPhase::Running, "report (1).pdf")
    );
}

#[test]
fn clearing_keeps_running_downloads() {
    let mut downloads = Downloads::default();
    let finished = begun(&mut downloads, "a");
    let active = begun(&mut downloads, "b");
    let path = PathBuf::from("/downloads/report.pdf");
    let done = download("a", Some(&path), 100, DownloadState::Finished);
    assert!(
        downloads
            .follow(&done)
            .is_some_and(|update| update.finished)
    );
    downloads.follow(&download("b", Some(&path), 50, DownloadState::Running));

    let cleared: Vec<DownloadKey> = downloads
        .clear_ended(ProfileKey::Private)
        .into_iter()
        .map(|item| item.key)
        .collect();
    assert_eq!(cleared, [finished]);
    assert!(downloads.item(active).is_some());
    let activity = downloads.activity(ProfileKey::Private);
    assert_eq!(activity.running, 1);
    assert_eq!(activity.fraction, Some(0.5));
}
