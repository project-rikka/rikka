use std::path::{Path, PathBuf};

use browser_model::{DownloadKey, Downloads, ProfileKey, StartedDownload};
use rikka_web::{Download, DownloadId, DownloadState};

fn begun(downloads: &mut Downloads, profile: ProfileKey, path: &Path) -> DownloadKey {
    let key = downloads.begin(StartedDownload {
        profile,
        url: "https://example.com/report.pdf".to_owned(),
        name: "report.pdf".to_owned(),
        mime: "application/pdf".to_owned(),
        total: Some(100),
        stored: None,
    });
    downloads.chosen(key, path);
    key
}

fn progress(id: &str, path: &Path, received: u64, state: DownloadState) -> Download {
    Download {
        id: DownloadId(id.to_owned()),
        uri: "https://example.com/report.pdf".to_owned(),
        referrer: None,
        private: true,
        path: path.to_owned(),
        mime_type: None,
        state,
        received,
        total: Some(100),
        started: None,
        error: None,
    }
}

#[test]
fn clearing_keeps_running_downloads_and_other_profiles() {
    let mut downloads = Downloads::default();
    let done = PathBuf::from("/downloads/done.bin");
    let running = PathBuf::from("/downloads/running.bin");
    let finished = begun(&mut downloads, ProfileKey::Private, &done);
    let active = begun(&mut downloads, ProfileKey::Private, &running);
    downloads.update_progress(&progress("a", &done, 100, DownloadState::Finished));
    downloads.update_progress(&progress("b", &running, 50, DownloadState::Downloading));

    let cleared: Vec<DownloadKey> = downloads
        .clear_ended(ProfileKey::Private)
        .into_iter()
        .map(|item| item.key)
        .collect();
    assert_eq!(cleared, [finished]);
    assert!(downloads.item(active).is_some());
    assert!(downloads.claims(&running));
    let activity = downloads.activity(ProfileKey::Private);
    assert_eq!(activity.running, 1);
    assert_eq!(activity.fraction, Some(0.5));
}
