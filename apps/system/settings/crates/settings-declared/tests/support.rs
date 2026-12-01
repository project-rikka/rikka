use std::path::Path;

use rikka_settings::{Catalog, Key, Layers, Role, Schema, Scope};
use settings_declared::{SettingId, Survey};
use tempfile::TempDir;

pub(crate) fn catalog() -> Catalog {
    Catalog::new()
        .schema(
            Schema::new("rikka.windows")
                .key(Key::string("layout", "floating").choices(["floating", "tiling"]))
                .key(Key::int("gap", 8).range(0..=64))
                .key(Key::list("recent", []).role(Role::State)),
        )
        .instanced(
            "display",
            Schema::new("rikka.displays").key(Key::float("scale", 1.0).range(0.5..=4.0)),
        )
}

pub(crate) struct Folders {
    system: TempDir,
    pub(crate) machine: TempDir,
    pub(crate) person: TempDir,
    pub(crate) user: TempDir,
}

impl Folders {
    pub(crate) fn new() -> Self {
        Self {
            system: tempfile::tempdir().unwrap(),
            machine: tempfile::tempdir().unwrap(),
            person: tempfile::tempdir().unwrap(),
            user: tempfile::tempdir().unwrap(),
        }
    }

    pub(crate) fn survey(&self) -> Survey {
        let layers = Layers::new(self.system.path(), self.user.path())
            .declared(Scope::Machine, self.machine.path())
            .declared(Scope::User, self.person.path());
        Survey::read(&catalog(), &layers).unwrap()
    }
}

pub(crate) fn put(folder: &Path, domain: &str, contents: &str) {
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(folder.join(format!("{domain}.toml")), contents).unwrap();
}

pub(crate) fn id(domain: &str, name: &str) -> SettingId {
    SettingId {
        domain: domain.to_owned(),
        name: name.to_owned(),
    }
}
