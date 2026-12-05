use std::time::Duration;

use launcher_install::Progress;
use rikka_net::CancelToken;
use tokio::sync::Mutex;

use crate::clients::{Client, Clients};
use crate::error::{Error, Result};
use crate::fs;
use crate::manifest::{Manifest, Platform};
use crate::releases::Releases;
use crate::requirement::Host;
use crate::version::Version;

const MANIFEST_WAIT: Duration = Duration::from_secs(10);

const KEPT_RELEASES: usize = 2;

#[derive(Debug)]
pub struct Updater {
    releases: Releases,
    clients: Clients,
    platform: launcher_meta::Platform,
    installing: Mutex<()>,
}

impl Updater {
    #[must_use]
    pub fn new(releases: Releases, clients: Clients) -> Updater {
        Updater {
            releases,
            clients,
            platform: launcher_meta::Platform::current(),
            installing: Mutex::new(()),
        }
    }

    #[must_use]
    pub fn releases(&self) -> &Releases {
        &self.releases
    }

    #[must_use]
    pub fn clients(&self) -> &Clients {
        &self.clients
    }

    pub async fn latest(&self, cancel: CancelToken) -> Result<Manifest> {
        let (manifest, bytes) = self.releases.latest(cancel).await?;
        self.clients.remember(&bytes)?;
        Ok(manifest)
    }

    pub fn platform<'m>(&self, manifest: &'m Manifest, host: &Host) -> Result<&'m Platform> {
        let platform = manifest
            .platform(self.platform)
            .ok_or_else(|| Error::NoPlatform {
                version: manifest.version,
                platform: crate::manifest::platform_key(self.platform),
            })?;
        let unmet = host.unmet(&platform.requires);
        match unmet.is_empty() {
            true => Ok(platform),
            false => Err(Error::Unmet {
                version: manifest.version,
                unmet,
            }),
        }
    }

    pub async fn adopt(
        &self,
        manifest: &Manifest,
        host: &Host,
        cancel: CancelToken,
        report: impl Fn(Progress) + Send + Sync + 'static,
    ) -> Result<Client> {
        let platform = self.platform(manifest, host)?;
        let _installing = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(Error::Cancelled),
            installing = self.installing.lock() => installing,
        };
        if let Some(installed) = self.clients.get(manifest.version)? {
            return Ok(installed);
        }
        let client = self
            .clients
            .install(&self.releases, manifest, platform, cancel, report)
            .await?;
        let kept: Vec<Version> = self
            .clients
            .installed()?
            .iter()
            .filter(|installed| host.meets(&installed.requires))
            .filter_map(Client::version)
            .take(KEPT_RELEASES)
            .collect();
        let clients = self.clients.clone();
        fs::blocking(move || clients.prune(&kept)).await?;
        Ok(client)
    }

    pub async fn prepare(
        &self,
        host: &Host,
        cancel: CancelToken,
        report: impl Fn(Progress) + Send + Sync + 'static,
    ) -> Result<Client> {
        let latest = match tokio::time::timeout(MANIFEST_WAIT, self.latest(cancel.clone())).await {
            Ok(Ok(manifest)) => Some(manifest),
            Ok(Err(Error::Cancelled)) => return Err(Error::Cancelled),
            Ok(Err(error)) => {
                tracing::warn!("using the remembered Rikka Client release: {error}");
                self.clients.remembered()
            }
            Err(_) => {
                tracing::warn!(
                    "the Rikka Client release took too long to read; using the remembered one"
                );
                self.clients.remembered()
            }
        };
        let installed = self.clients.newest_usable(host)?;
        if let Some(manifest) = latest
            && installed
                .as_ref()
                .is_none_or(|client| client.version() < Some(manifest.version))
        {
            match self.adopt(&manifest, host, cancel, report).await {
                Ok(client) => return Ok(client),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(error) if installed.is_some() => {
                    tracing::warn!("keeping the installed Rikka Client: {error}");
                }
                Err(error) => return Err(error),
            }
        }
        installed.ok_or(Error::NoClient)
    }
}
