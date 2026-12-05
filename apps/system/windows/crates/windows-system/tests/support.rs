use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use rikka_nix::{Draft, Module, Modules};
use tempfile::TempDir;
use windows_system::Readiness;

const RELEASE: &str = "6.17.2";
const UNWRITABLE_EVEN_FOR_ROOT: &str = "/proc/sys/kernel/osrelease";
pub(crate) const MODULE_DIRECTORY: &str = "run/booted-system/kernel-modules/lib/modules/6.17.2";

pub(crate) struct Tree {
    folder: TempDir,
}

impl Tree {
    pub(crate) fn ready() -> Self {
        let tree = Self {
            folder: tempfile::tempdir().expect("it creates a temporary folder"),
        };
        tree.write("proc/sys/kernel/osrelease", &format!("{RELEASE}\n"));
        tree.write("dev/ntsync", "");
        tree.write("proc/sys/user/max_user_namespaces", "127105\n");
        tree.write(
            "run/opengl-driver/share/vulkan/icd.d/radeon_icd.x86_64.json",
            "{}",
        );
        tree.write("run/opengl-driver-32/lib/libGL.so", "");
        tree.write("run/wrappers/bin/gamescope", "");
        tree
    }

    pub(crate) fn write(&self, relative: &str, contents: &str) {
        let path = self.folder.path().join(relative);
        fs::create_dir_all(path.parent().expect("it has a parent")).expect("it creates folders");
        fs::write(path, contents).expect("it writes");
    }

    pub(crate) fn remove(&self, relative: &str) {
        let path = self.folder.path().join(relative);
        match path.is_dir() {
            true => fs::remove_dir_all(path).expect("it removes the folder"),
            false => fs::remove_file(path).expect("it removes the file"),
        }
    }

    pub(crate) fn deny(&self, relative: &str) {
        self.remove(relative);
        symlink(UNWRITABLE_EVEN_FOR_ROOT, self.folder.path().join(relative)).expect("it links");
    }

    pub(crate) fn readiness(&self) -> Readiness {
        Readiness::probe(self.folder.path())
    }
}

pub(crate) fn modules(sources: &[(Module, &str)]) -> Modules {
    let folder = tempfile::tempdir().expect("it creates a temporary folder");
    for (module, source) in sources {
        fs::write(folder.path().join(module.file_name()), source).expect("it writes");
    }
    Modules::read(folder.path()).expect("it reads the modules")
}

pub(crate) fn saved(draft: &Draft) -> Modules {
    let folder = tempfile::tempdir().expect("it creates a temporary folder");
    write_edited(draft, folder.path());
    Modules::read(folder.path()).expect("it reads the modules")
}

fn write_edited(draft: &Draft, folder: &Path) {
    for module in Module::ALL {
        fs::write(
            folder.join(module.file_name()),
            draft.edited(module).source(),
        )
        .expect("it writes");
    }
}
