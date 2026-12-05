use std::fs;
use std::path::PathBuf;

use windows_prefix::{Access, DriveLetter, Error, Grant, GrantTarget, UserFolder};

use crate::support::{initialized, store};

fn grant(host_path: PathBuf, target: GrantTarget) -> Grant {
    Grant {
        host_path,
        access: Access::ReadOnly,
        target,
    }
}

#[test]
fn isolation_replaces_host_links_with_prefix_folders() {
    let store = store();
    let prefix = initialized(&store, "Isolated");
    let lock = prefix.lock_exclusive().expect("locked");
    lock.isolate().expect("isolated");
    let dosdevices = prefix.dosdevices();
    assert_eq!(
        fs::read_link(dosdevices.join("z:")).expect("z: held vacant"),
        PathBuf::from("../vacant")
    );
    assert!(
        fs::read_dir(prefix.wine_prefix().join("vacant"))
            .expect("vacant drive folder")
            .next()
            .is_none()
    );
    assert_eq!(
        fs::read_link(dosdevices.join("c:")).expect("c: kept"),
        PathBuf::from("../drive_c")
    );
    for folder in UserFolder::ALL {
        let path = prefix.user_folder(folder);
        let found = fs::symlink_metadata(&path).expect("folder exists");
        assert!(
            found.is_dir() && !found.file_type().is_symlink(),
            "{folder:?}"
        );
    }
    assert!(
        prefix
            .user_folder(UserFolder::Downloads)
            .join("setup.exe")
            .exists()
    );
    lock.isolate().expect("isolation is repeatable");
}

#[test]
fn grants_become_drive_and_folder_links() {
    let store = store();
    let prefix = initialized(&store, "Granted");
    let games = store.folder.path().join("games");
    let music = store.folder.path().join("music");
    fs::create_dir_all(&games).expect("games");
    fs::create_dir_all(&music).expect("music");
    let drive = DriveLetter::new('G').expect("valid letter");
    let lock = prefix.lock_exclusive().expect("locked");
    lock.set_grants(vec![
        grant(games.clone(), GrantTarget::Drive(drive)),
        grant(music.clone(), GrantTarget::UserFolder(UserFolder::Music)),
    ])
    .expect("granted");
    assert_eq!(
        fs::read_link(prefix.dosdevices().join("g:")).expect("g: link"),
        games
    );
    assert_eq!(
        fs::read_link(prefix.user_folder(UserFolder::Music)).expect("music link"),
        music
    );
    assert_eq!(prefix.metadata().expect("metadata").grants.len(), 2);

    lock.set_grants(vec![grant(
        music.clone(),
        GrantTarget::UserFolder(UserFolder::Music),
    )])
    .expect("narrowed");
    assert!(fs::symlink_metadata(prefix.dosdevices().join("g:")).is_err());
    assert!(music.exists());
}

#[test]
fn grants_are_validated() {
    let store = store();
    let prefix = initialized(&store, "Invalid");
    let lock = prefix.lock_exclusive().expect("locked");
    let host = store.folder.path().to_path_buf();
    let drive = GrantTarget::Drive(DriveLetter::new('d').expect("valid letter"));
    assert!(matches!(
        lock.set_grants(vec![grant(host.clone(), drive), grant(host.clone(), drive)]),
        Err(Error::DuplicateDrive(_))
    ));
    assert!(matches!(
        lock.set_grants(vec![grant(PathBuf::from("relative"), drive)]),
        Err(Error::RelativeGrant { .. })
    ));
    assert!(matches!(
        DriveLetter::new('c'),
        Err(Error::InvalidDriveLetter('c'))
    ));
    assert!(matches!(
        lock.set_grants(vec![grant(
            host,
            GrantTarget::UserFolder(UserFolder::Downloads)
        )]),
        Err(Error::OccupiedFolder { .. })
    ));
}
