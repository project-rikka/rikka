use std::fs;
use std::path::PathBuf;

use windows_prefix::{Access, DriveLetter, Grant, GrantTarget, UserFolder};

use crate::support::{initialized, store};

#[test]
fn inspection_paths_follow_proton_layout() {
    let store = store();
    let prefix = initialized(&store, "Layout");
    let pfx = prefix.root().join("pfx");
    assert!(prefix.is_initialized());
    assert_eq!(prefix.wine_prefix(), pfx);
    assert_eq!(prefix.drive_c(), pfx.join("drive_c"));
    assert_eq!(prefix.system32(), pfx.join("drive_c/windows/system32"));
    assert_eq!(prefix.syswow64(), pfx.join("drive_c/windows/syswow64"));
    assert_eq!(prefix.user_dir(), pfx.join("drive_c/users/steamuser"));
    assert_eq!(
        prefix.common_start_menu(),
        pfx.join("drive_c/ProgramData/Microsoft/Windows/Start Menu/Programs")
    );
    assert_eq!(
        prefix.user_start_menu(),
        pfx.join("drive_c/users/steamuser/AppData/Roaming/Microsoft/Windows/Start Menu/Programs")
    );
}

#[test]
fn converts_between_unix_and_windows_paths() {
    let store = store();
    let prefix = initialized(&store, "Paths");
    let games = store.folder.path().join("games");
    fs::create_dir_all(games.join("Steam Library")).expect("games");
    let lock = prefix.lock_exclusive().expect("locked");
    lock.set_grants(vec![Grant {
        host_path: games.clone(),
        access: Access::ReadWrite,
        target: GrantTarget::Drive(DriveLetter::new('d').expect("valid letter")),
    }])
    .expect("granted");
    fs::create_dir_all(prefix.drive_c().join("Program Files/Game")).expect("game folder");

    let cases = [
        (
            "C:\\program files\\GAME\\game.exe",
            prefix.drive_c().join("Program Files/Game/game.exe"),
        ),
        ("c:/windows/../windows/system32", prefix.system32()),
        ("D:\\steam library", games.join("Steam Library")),
        ("\\\\?\\C:\\users", prefix.drive_c().join("users")),
    ];
    for (windows, unix) in cases {
        assert_eq!(prefix.to_unix_path(windows), Some(unix), "{windows}");
    }
    assert_eq!(prefix.to_unix_path("Z:\\etc"), None);
    assert_eq!(prefix.to_unix_path("relative\\path"), None);

    let documents = prefix.user_folder(UserFolder::Documents).join("save.dat");
    let cases = [
        (
            prefix.drive_c().join("Program Files/Game/game.exe"),
            "C:\\Program Files\\Game\\game.exe",
        ),
        (prefix.drive_c(), "C:\\"),
        (
            games.join("Steam Library/new.txt"),
            "D:\\Steam Library\\new.txt",
        ),
        (documents, "C:\\users\\steamuser\\Documents\\save.dat"),
    ];
    for (unix, windows) in cases {
        assert_eq!(
            prefix.to_windows_path(&unix).as_deref(),
            Some(windows),
            "{}",
            unix.display()
        );
    }
    assert_eq!(prefix.to_windows_path(&PathBuf::from("/etc/passwd")), None);
}
