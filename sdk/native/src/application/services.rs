use std::sync::Arc;

use rikka_app_manifest::{LANGUAGE_KEY, Manifest};
use rikka_sync::RwLock;

use crate::abi::violation;
use crate::credentials::Credentials;
use crate::settings::Settings;

#[derive(Debug)]
pub(crate) struct Services {
    id: String,
    name: String,
    manifest: Option<Manifest>,
    settings: Arc<Settings>,
    credentials: Arc<Credentials>,
}

static CURRENT: RwLock<Option<Arc<Services>>> = RwLock::new(None);

impl Services {
    pub(crate) fn bare(id: &str) -> Services {
        let schema = rikka_app_manifest::bare_settings(id).unwrap_or_else(|error| match error {
            rikka_app_manifest::Error::Invalid { reason, .. } => violation(reason),
            other => violation(other),
        });
        Services::new(id.to_owned(), id.to_owned(), None, Settings::open(schema))
    }

    pub(crate) fn from_manifest(text: &str) -> Services {
        let manifest = Manifest::parse(text)
            .unwrap_or_else(|error| violation(format!("invalid manifest: {error}")));
        let settings = Settings::open(manifest.settings().clone());
        let name = manifest.name().default_text().to_owned();
        Services::new(manifest.id().to_owned(), name, Some(manifest), settings)
    }

    fn new(
        id: String,
        name: String,
        manifest: Option<Manifest>,
        settings: Arc<Settings>,
    ) -> Services {
        Services {
            credentials: Arc::new(Credentials::new(id.clone(), name.clone())),
            settings,
            id,
            name,
            manifest,
        }
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn manifest(&self) -> Option<&Manifest> {
        self.manifest.as_ref()
    }

    pub(crate) fn settings(&self) -> &Arc<Settings> {
        &self.settings
    }

    pub(crate) fn credentials(&self) -> &Arc<Credentials> {
        &self.credentials
    }
}

pub(super) fn install(services: Services) -> Arc<Services> {
    let services = Arc::new(services);
    let chosen = services.settings.string(LANGUAGE_KEY);
    if !chosen.is_empty() {
        rikka_i18n::choose_language(Some(&chosen));
    }
    *CURRENT.write() = Some(Arc::clone(&services));
    services
}

pub(crate) fn current_services() -> Option<Arc<Services>> {
    CURRENT.read().clone()
}
