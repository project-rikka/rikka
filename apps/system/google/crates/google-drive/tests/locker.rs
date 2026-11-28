use std::path::Path;
use std::sync::Arc;

use google_drive::{Error, File, Locker, Scope, Sealing, Shelf};
use google_locker::{Keyfile, Thumbnail};
use rikka_net::CancelToken;

use crate::fake::FakeDrive;

const PASSPHRASE: &str = "a long locker passphrase";
const ROOT: &str = "root-id";

async fn locker(fake: &FakeDrive) -> (Locker, File) {
    let drive = fake.drive().await;
    let (keyfile, _) = Keyfile::create(PASSPHRASE).unwrap();
    let root = drive
        .create_locker(ROOT, "Private", &keyfile)
        .await
        .unwrap();
    let keyfiles = drive.keyfiles(root.locker().unwrap()).await.unwrap();
    let key = keyfiles[0].1.unlock(PASSPHRASE).unwrap();
    let types = Arc::new(rikka_mime::Database::builtin());
    (Locker::new(drive, key, types), root)
}

fn written(folder: &Path, name: &str, content: &[u8]) -> std::path::PathBuf {
    let path = folder.join(name);
    std::fs::write(&path, content).unwrap();
    path
}

fn content(length: usize) -> Vec<u8> {
    (0..length).map(|at| (at % 251) as u8).collect()
}

async fn read_back(locker: &Locker, file: &File, folder: &Path) -> google_drive::Result<Vec<u8>> {
    let destination = folder.join(format!("read-{}", file.id));
    locker
        .download(file, &destination, CancelToken::new(), |_| {})
        .await?;
    Ok(std::fs::read(destination).unwrap())
}

#[tokio::test]
async fn encrypted_uploads_hide_names_and_contents_from_drive() {
    let fake = FakeDrive::start();
    let (locker, root) = locker(&fake).await;
    let folder = tempfile::tempdir().unwrap();
    let plain = content(1_500_000);
    let source = written(folder.path(), "source", &plain);
    let thumbnail = Thumbnail {
        width: 2,
        height: 1,
        picture: vec![1, 2, 3],
    };

    let uploaded = locker
        .upload(
            &source,
            &root.id,
            "決算 2026.pdf",
            Some(thumbnail.clone()),
            CancelToken::new(),
            |_| {},
        )
        .await
        .unwrap();

    assert_eq!(uploaded.name, "決算 2026.pdf");
    assert_eq!(uploaded.size, Some(plain.len() as u64));
    assert_eq!(uploaded.mime_type, "application/pdf");
    assert_eq!(uploaded.sealing(), Some(Sealing::Member));
    for stored in fake.stored() {
        assert!(!stored.meta["name"].as_str().unwrap().contains("決算"));
        assert!(
            !stored
                .content
                .windows(64)
                .any(|window| window == &plain[1000..1064])
        );
    }
    let listed: Vec<String> = fake
        .drive()
        .await
        .list_all(&Scope::Folder(root.id.clone()))
        .await
        .unwrap()
        .into_iter()
        .filter(File::is_sealed)
        .map(|file| locker.reveal(file).name)
        .collect();
    assert_eq!(listed, ["決算 2026.pdf"]);
    assert!(read_back(&locker, &uploaded, folder.path()).await.unwrap() == plain);

    let shelf = Shelf::new(folder.path().join("shelf"));
    let metadata = locker.metadata(&uploaded, &shelf).await.unwrap();
    assert_eq!(metadata.thumbnail, Some(thumbnail));
    let media = fake.asked(&format!("/drive/v3/files/{}", uploaded.id));
    assert!(
        media
            .iter()
            .any(|request| request.header("range").is_some())
    );
}

#[tokio::test]
async fn saving_replaces_the_contents_of_the_same_item() {
    let fake = FakeDrive::start();
    let (locker, root) = locker(&fake).await;
    let folder = tempfile::tempdir().unwrap();
    let first = written(folder.path(), "first", b"first draft");
    let uploaded = locker
        .upload(
            &first,
            &root.id,
            "draft.txt",
            None,
            CancelToken::new(),
            |_| {},
        )
        .await
        .unwrap();
    let second = written(folder.path(), "second", b"the second, longer draft");

    let saved = locker
        .save(&uploaded, &second, None, CancelToken::new(), |_| {})
        .await
        .unwrap();

    assert_eq!(saved.id, uploaded.id);
    assert_eq!(saved.name, "draft.txt");
    assert_eq!(
        read_back(&locker, &saved, folder.path()).await.unwrap(),
        b"the second, longer draft"
    );
}

#[tokio::test]
async fn carrying_moves_files_into_and_out_of_a_locker() {
    let fake = FakeDrive::start();
    let (locker, root) = locker(&fake).await;
    let drive = fake.drive().await;
    let folder = tempfile::tempdir().unwrap();
    fake.put("plain-1", "notes.txt", ROOT, b"meeting notes");
    let plain = drive.get("plain-1").await.unwrap();

    let carried = drive
        .carry(
            &plain,
            None,
            Some(&locker),
            &root.id,
            CancelToken::new(),
            |_| {},
        )
        .await
        .unwrap();

    assert_eq!(carried.left, 0);
    assert_eq!(carried.file.name, "notes.txt");
    assert!(!fake.state.lock().unwrap().files.contains_key("plain-1"));
    assert_eq!(
        read_back(&locker, &carried.file, folder.path())
            .await
            .unwrap(),
        b"meeting notes"
    );

    let back = drive
        .carry(
            &carried.file,
            Some(&locker),
            None,
            ROOT,
            CancelToken::new(),
            |_| {},
        )
        .await
        .unwrap();

    assert_eq!(back.file.name, "notes.txt");
    assert_eq!(back.file.locker(), None);
    let state = fake.state.lock().unwrap();
    assert_eq!(state.files[&back.file.id].content, b"meeting notes");
    assert_eq!(state.files[&carried.file.id].meta["trashed"], true);
}

#[tokio::test]
async fn shortcuts_stay_and_their_targets_survive_a_carry() {
    let fake = FakeDrive::start();
    let (locker, root) = locker(&fake).await;
    let drive = fake.drive().await;
    fake.put_meta(
        serde_json::json!({
            "id": "shared",
            "name": "Shared",
            "mimeType": "application/vnd.google-apps.folder",
            "parents": ["elsewhere"],
        }),
        b"",
    );
    fake.put("inside", "inside.txt", "shared", b"keep me");
    fake.put_meta(
        serde_json::json!({
            "id": "link",
            "name": "Shared",
            "mimeType": "application/vnd.google-apps.shortcut",
            "parents": [ROOT],
            "shortcutDetails": {
                "targetId": "shared",
                "targetMimeType": "application/vnd.google-apps.folder",
            },
        }),
        b"",
    );
    let shortcut = drive.get("link").await.unwrap();

    let carried = drive
        .carry(
            &shortcut,
            None,
            Some(&locker),
            &root.id,
            CancelToken::new(),
            |_| {},
        )
        .await
        .unwrap();

    assert_eq!(carried.left, 1);
    let state = fake.state.lock().unwrap();
    assert!(state.files.contains_key("link"));
    assert_eq!(state.files["inside"].content, b"keep me");
}

#[tokio::test]
async fn foreign_sealed_items_stay_in_a_carried_folder() {
    let fake = FakeDrive::start();
    let (locker, root) = locker(&fake).await;
    let drive = fake.drive().await;
    fake.put_meta(
        serde_json::json!({
            "id": "mixed",
            "name": "Mixed",
            "mimeType": "application/vnd.google-apps.folder",
            "parents": [ROOT],
            "capabilities": { "canDelete": true },
        }),
        b"",
    );
    fake.put("plain", "plain.txt", "mixed", b"plain words");
    fake.put_meta(
        serde_json::json!({
            "id": "foreign",
            "name": "c2VhbGVk",
            "mimeType": "application/octet-stream",
            "parents": ["mixed"],
            "size": "3",
            "properties": { "rikkaLocker": "AAAAAAAAAAAAAAAAAAAAAA" },
        }),
        b"xyz",
    );
    let folder = drive.get("mixed").await.unwrap();

    let carried = drive
        .carry(
            &folder,
            None,
            Some(&locker),
            &root.id,
            CancelToken::new(),
            |_| {},
        )
        .await
        .unwrap();

    assert_eq!(carried.left, 1);
    let state = fake.state.lock().unwrap();
    assert!(!state.files.contains_key("plain"));
    assert_eq!(state.files["foreign"].content, b"xyz");
    assert!(state.files.contains_key("mixed"));
}

#[tokio::test]
async fn drive_cannot_swap_encrypted_contents() {
    let fake = FakeDrive::start();
    let (locker, root) = locker(&fake).await;
    let folder = tempfile::tempdir().unwrap();
    let mut uploaded = Vec::new();
    for (name, text) in [("a.txt", b"alpha"), ("b.txt", b"bravo")] {
        let source = written(folder.path(), name, text);
        uploaded.push(
            locker
                .upload(&source, &root.id, name, None, CancelToken::new(), |_| {})
                .await
                .unwrap(),
        );
    }
    {
        let mut state = fake.state.lock().unwrap();
        let first = state.files[&uploaded[0].id].content.clone();
        let second = state.files[&uploaded[1].id].content.clone();
        state.files.get_mut(&uploaded[0].id).unwrap().content = second;
        state.files.get_mut(&uploaded[1].id).unwrap().content = first;
    }

    let swapped = read_back(&locker, &uploaded[0], folder.path()).await;

    assert!(matches!(
        swapped,
        Err(Error::Locker(google_locker::Error::Tampered))
    ));
}
