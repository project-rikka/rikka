use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use tempfile::TempDir;
use windows_prefix::{Prefix, Prefixes, UserFolder};

const DATA: &str = "apps/system/windows/crates/windows-prefix/tests/data";

pub(crate) struct Store {
    pub(crate) folder: TempDir,
    pub(crate) prefixes: Prefixes,
}

pub(crate) fn store() -> Store {
    let folder = tempfile::tempdir().expect("temporary folder");
    let prefixes = Prefixes::new(folder.path().join("prefixes"));
    Store { folder, prefixes }
}

pub(crate) fn initialized(store: &Store, name: &str) -> Prefix {
    let prefix = store
        .prefixes
        .create(name)
        .expect("prefix is created")
        .prefix;
    let wine_prefix = prefix.wine_prefix();
    for hive in ["system.reg", "user.reg", "userdef.reg"] {
        fs::create_dir_all(&wine_prefix).expect("wine prefix folder");
        fs::copy(Path::new(DATA).join(hive), wine_prefix.join(hive)).expect("hive is copied");
    }
    for folder in [prefix.system32(), prefix.syswow64(), prefix.dosdevices()] {
        fs::create_dir_all(folder).expect("folder is created");
    }
    symlink("../drive_c", prefix.dosdevices().join("c:")).expect("c: link");
    symlink("/", prefix.dosdevices().join("z:")).expect("z: link");
    fs::create_dir_all(prefix.user_folder(UserFolder::AppData).join("Roaming"))
        .expect("appdata folder");
    for folder in [
        UserFolder::Documents,
        UserFolder::Desktop,
        UserFolder::Templates,
    ] {
        let target = prefix
            .home()
            .join(folder.relative_path().rsplit('/').next().expect("name"));
        fs::create_dir_all(&target).expect("home folder");
        let link = prefix.user_folder(folder);
        fs::create_dir_all(link.parent().expect("parent")).expect("link parent");
        symlink(&target, link).expect("shell folder link");
    }
    fs::create_dir_all(prefix.user_folder(UserFolder::Downloads)).expect("downloads");
    fs::write(
        prefix.user_folder(UserFolder::Downloads).join("setup.exe"),
        b"MZ",
    )
    .expect("file");
    prefix
}
