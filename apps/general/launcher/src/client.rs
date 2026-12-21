use std::path::PathBuf;
use std::sync::Arc;

use launcher_install::{JavaChoice, blocking};
use launcher_meta::GameTarget;
use launcher_release::{Client, Host, Manifest, Requirement, Version};
use rikka_app::prelude::*;
use rikka_net::CancelToken;

use crate::launcher::Launcher;
use crate::target;

const DEVELOPMENT_CLIENT: &str = "RIKKA_CLIENT_PATH";

#[derive(Clone, Debug, Default)]
pub(crate) struct RikkaClient {
    pub(crate) installed: Option<Client>,
    pub(crate) available: Option<Manifest>,
    pub(crate) downloading: bool,
}

struct Checked {
    host: Host,
    installed: Result<Option<Client>, String>,
    latest: Result<Manifest, String>,
}

pub(crate) fn development() -> Option<PathBuf> {
    std::env::var_os(DEVELOPMENT_CLIENT)
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
}

impl RikkaClient {
    pub(crate) fn label(&self) -> Label {
        match &self.installed {
            Some(client) => match client.version() {
                Some(version) => version.to_string().into(),
                None => tr!("launcher.settings.client-development"),
            },
            None => tr!("launcher.settings.client-missing"),
        }
    }

    fn installed_version(&self) -> Option<Version> {
        self.installed.as_ref().and_then(Client::version)
    }
}

impl Launcher {
    pub(crate) fn target(&self) -> GameTarget {
        self.client
            .available
            .as_ref()
            .map(|manifest| manifest.game.target())
            .or_else(|| {
                self.client
                    .installed
                    .as_ref()
                    .map(|client| client.game.target())
            })
            .unwrap_or_else(target::built)
    }

    pub(crate) fn check_client(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        if let Some(folder) = development() {
            match Client::open_development(&folder) {
                Ok(client) => self.client.installed = Some(client),
                Err(error) => self.fail(error.to_string()),
            }
            return;
        }
        let java = self.preferences.java_choice();
        spawn_keyed(
            "launcher-client-check",
            async move {
                let probed = services.clone();
                let (host, installed) = blocking(move || {
                    let host = Host::current(&java);
                    let installed = probed
                        .updater
                        .clients()
                        .newest_usable(&host)
                        .map_err(|error| error.to_string());
                    (host, installed)
                })
                .await;
                let latest = services
                    .updater
                    .latest(CancelToken::new())
                    .await
                    .map_err(|error| error.to_string());
                Checked {
                    host,
                    installed,
                    latest,
                }
            },
            |launcher: &mut Launcher, checked: Checked| launcher.client_checked(checked),
        );
    }

    fn client_checked(&mut self, checked: Checked) {
        self.apply_check(checked);
        self.search_for_target();
    }

    fn apply_check(&mut self, checked: Checked) {
        match checked.installed {
            Ok(installed) => self.client.installed = installed,
            Err(error) => self.fail(error),
        }
        let manifest = match checked.latest {
            Ok(manifest) => manifest,
            Err(error) => {
                tracing::warn!("failed to read the latest Rikka Client release: {error}");
                return;
            }
        };
        #[cfg(windows)]
        crate::upgrade::offer(self, &manifest);
        if self
            .client
            .installed_version()
            .is_some_and(|installed| installed >= manifest.version)
        {
            return;
        }
        let Some(services) = self.services() else {
            return;
        };
        match services.updater.platform(&manifest, &checked.host) {
            Ok(_) => {}
            Err(launcher_release::Error::Unmet { version, unmet }) => {
                let custom_java = matches!(self.preferences.java_choice(), JavaChoice::Custom(_));
                self.tell(unmet_notice(version, &unmet, custom_java));
                return;
            }
            Err(error) => {
                self.fail(error.to_string());
                return;
            }
        }
        self.client.available = Some(manifest.clone());
        self.client.downloading = true;
        let host = checked.host;
        let manifest = Arc::new(manifest);
        spawn_keyed(
            "launcher-client-download",
            async move {
                services
                    .updater
                    .adopt(&manifest, &host, CancelToken::new(), |_| {})
                    .await
                    .map_err(|error| error.to_string())
            },
            |launcher: &mut Launcher, adopted: Result<Client, String>| {
                launcher.client.downloading = false;
                match adopted {
                    Ok(client) => launcher.client_ready(client),
                    Err(error) => {
                        launcher.client.available = None;
                        tracing::warn!("failed to download Rikka Client: {error}");
                    }
                }
            },
        );
    }

    pub(crate) fn client_ready(&mut self, client: Client) {
        if self
            .client
            .available
            .as_ref()
            .is_some_and(|manifest| Some(manifest.version) <= client.version())
        {
            self.client.available = None;
        }
        self.client.installed = Some(client);
        self.search_for_target();
    }
}

fn unmet_notice(version: Version, unmet: &[Requirement], custom_java: bool) -> Label {
    let version = version.to_string();
    let java = unmet.iter().find_map(|requirement| match requirement {
        Requirement::Java { major } => Some(*major),
        _ => None,
    });
    match java.filter(|_| custom_java && unmet.len() == 1) {
        Some(major) => tr!(
            "launcher.client.needs-java",
            version = &version,
            major = &major.to_string()
        ),
        None => tr!("launcher.client.blocked", version = &version),
    }
}
