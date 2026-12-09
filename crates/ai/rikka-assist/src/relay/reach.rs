use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use rikka_mcp::Client;
use tokio::sync::Mutex;

use crate::endpoint::{self, Endpoint};

const CLIENT_NAME: &str = "rikka-assist-relay";

const LAUNCH_PATIENCE: Duration = Duration::from_secs(60);

pub(super) struct Reach {
    kit: String,
    folder: PathBuf,
    client: Mutex<Option<Client>>,
}

impl Reach {
    pub(super) fn new(kit: &str, folder: PathBuf) -> Reach {
        Reach {
            kit: kit.to_owned(),
            folder,
            client: Mutex::new(None),
        }
    }

    pub(super) fn kit(&self) -> &str {
        &self.kit
    }

    pub(super) async fn client(&self) -> Result<Client, String> {
        let mut held = self.client.lock().await;
        if let Some(client) = held.as_ref().filter(|client| !client.is_closed()) {
            return Ok(client.clone());
        }
        let client = self.reached().await?;
        *held = Some(client.clone());
        Ok(client)
    }

    async fn reached(&self) -> Result<Client, String> {
        endpoint::prepare(&self.folder)
            .map_err(|error| format!("failed to prepare {}: {error}", self.folder.display()))?;
        let (watcher, mut appeared) = endpoint::appearing(&self.folder)
            .map_err(|error| format!("failed to watch for {}: {error}", self.kit))?;

        for endpoint in self.running() {
            if let Some(client) = self.connected(&endpoint).await {
                return Ok(client);
            }
        }

        self.launch()?;
        let arrived = tokio::time::timeout(LAUNCH_PATIENCE, async {
            while let Some(endpoint) = appeared.recv().await {
                if !endpoint.serves(&self.kit) {
                    continue;
                }
                if let Some(client) = self.connected(&endpoint).await {
                    return Some(client);
                }
            }
            None
        })
        .await;
        drop(watcher);
        match arrived {
            Ok(Some(client)) => Ok(client),
            Ok(None) | Err(_) => Err(format!(
                "{} did not open within {} seconds",
                self.kit,
                LAUNCH_PATIENCE.as_secs()
            )),
        }
    }

    fn running(&self) -> Vec<Endpoint> {
        let mut running: Vec<(SystemTime, Endpoint)> = endpoint::listed(&self.folder)
            .into_iter()
            .filter(|endpoint| endpoint.serves(&self.kit))
            .map(|endpoint| (modified(endpoint.path()), endpoint))
            .collect();
        running.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
        running.into_iter().map(|(_, endpoint)| endpoint).collect()
    }

    async fn connected(&self, endpoint: &Endpoint) -> Option<Client> {
        endpoint
            .client(CLIENT_NAME)
            .await
            .inspect_err(|failure| {
                tracing::debug!("failed to reach {}: {failure}", endpoint.path().display());
            })
            .ok()
            .map(|(client, _, _)| client)
    }

    fn launch(&self) -> Result<(), String> {
        let program = std::env::current_exe()
            .map_err(|error| format!("failed to find {} to open it: {error}", self.kit))?;
        rikka_open::spawn_detached(&mut Command::new(&program))
            .map(drop)
            .map_err(|error| format!("failed to open {}: {error}", self.kit))
    }
}

fn modified(path: &Path) -> SystemTime {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}
