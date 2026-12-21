use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use launcher_content::Catalog;
use launcher_install::{Installer, Store, blocking};
use launcher_instance::{Config, ContentChanges, ContentFile, ContentRecord, Instance, Instances};
use launcher_release::{Clients, GITHUB, Releases, Updater};

use crate::release;

pub(crate) static USER_AGENT: LazyLock<String> = LazyLock::new(|| {
    format!(
        "project-rikka/rikka-launcher/{} (rikka.sh)",
        release::label()
    )
});

const FOLDER: &str = "launcher";

const GAME: &str = "game";

const CLIENTS: &str = "rikka-client";

#[derive(Debug)]
pub(crate) struct Services {
    pub(crate) data: PathBuf,
    pub(crate) config: PathBuf,
    pub(crate) instances: Instances,
    pub(crate) installer: Installer,
    pub(crate) catalog: Catalog,
    pub(crate) updater: Updater,
}

impl Services {
    pub(crate) fn open() -> Result<Services, String> {
        let paths = rikka_dirs::Paths::resolve().map_err(|error| error.to_string())?;
        let data = paths.data_dir().join(FOLDER);
        let config = paths.config_dir().join(FOLDER);
        let installer = Installer::new(Store::new(data.join(GAME)), &USER_AGENT)
            .map_err(|error| error.to_string())?;
        let catalog = Catalog::new(&USER_AGENT).map_err(|error| error.to_string())?;
        let releases = Releases::new(GITHUB, &USER_AGENT).map_err(|error| error.to_string())?;
        let updater = Updater::new(releases, Clients::new(data.join(GAME).join(CLIENTS)));
        Ok(Services {
            instances: Instances::new(data.join("instances")),
            installer,
            catalog,
            updater,
            data,
            config,
        })
    }

    pub(crate) fn accounts_file(&self) -> PathBuf {
        self.config.join("accounts.json")
    }

    pub(crate) fn preferences_file(&self) -> PathBuf {
        self.config.join("preferences.json")
    }
}

pub(crate) struct Scanned {
    pub(crate) instance: Instance,
    pub(crate) files: Vec<ContentFile>,
    stored: BTreeMap<String, ContentRecord>,
}

impl Scanned {
    pub(crate) fn changes(&self) -> ContentChanges {
        ContentChanges::between(&self.stored, &self.instance.config.content)
    }
}

pub(crate) async fn scan(
    services: Arc<Services>,
    id: String,
) -> launcher_instance::Result<Scanned> {
    blocking(move || {
        let mut instance = services.instances.get(&id)?;
        let stored = instance.config.content.clone();
        let files = instance.content()?;
        Ok(Scanned {
            instance,
            files,
            stored,
        })
    })
    .await
}

pub(crate) async fn merge_content(
    services: Arc<Services>,
    id: String,
    changes: ContentChanges,
) -> launcher_instance::Result<Instance> {
    update(services, id, move |config| {
        changes.apply(&mut config.content)
    })
    .await
}

pub(crate) async fn update(
    services: Arc<Services>,
    id: String,
    change: impl FnOnce(&mut Config) + Send + 'static,
) -> launcher_instance::Result<Instance> {
    blocking(move || services.instances.update(&id, change)).await
}
