use std::path::Path;
use std::time::Duration;

use rikka_net::{CancelToken, Checksum, Client, Flow};

use crate::error::{Error, Result};
use crate::manifest::{Asset, MANIFEST, Manifest};
use crate::version::Version;

pub const GITHUB: &str = "https://github.com/project-rikka/rikka/releases";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

const READ_TIMEOUT: Duration = Duration::from_secs(60);

const MANIFEST_LIMIT: usize = 1 << 20;

#[derive(Clone, Debug)]
pub struct Releases {
    http: Client,
    origin: String,
}

impl Releases {
    pub fn new(origin: impl Into<String>, user_agent: &str) -> Result<Releases> {
        let origin = origin.into();
        let http = Client::builder()
            .user_agent(user_agent)
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .https_only(origin.starts_with("https://"))
            .build()
            .map_err(Error::download(&origin))?;
        Ok(Releases {
            http,
            origin: origin.trim_end_matches('/').to_owned(),
        })
    }

    pub async fn latest(&self, cancel: CancelToken) -> Result<(Manifest, Vec<u8>)> {
        let url = format!("{}/latest/download/{MANIFEST}", self.origin);
        let response = self
            .http
            .get(&url)
            .cancel_token(cancel)
            .send()
            .await
            .map_err(Error::download(&url))?;
        let bytes = response
            .error_for_status()
            .await
            .map_err(Error::download(&url))?
            .bytes_limited(MANIFEST_LIMIT)
            .await
            .map_err(Error::download(&url))?
            .to_vec();
        Ok((Manifest::from_json(&bytes)?, bytes))
    }

    pub(crate) async fn download(
        &self,
        version: Version,
        asset: &Asset,
        destination: &Path,
        cancel: CancelToken,
        mut progress: impl FnMut(u64) + Send + 'static,
    ) -> Result<()> {
        let url = format!("{}/download/v{version}/{}", self.origin, asset.name);
        let checksum = Checksum::sha256(&asset.sha256).map_err(Error::download(&url))?;
        self.http
            .download(&url, destination)
            .resume(false)
            .checksum(checksum)
            .cancel_token(cancel)
            .on_progress(move |transferred| {
                progress(transferred.transferred);
                Flow::Continue
            })
            .start()
            .await
            .map_err(Error::download(&url))?;
        let found = std::fs::metadata(destination)
            .map_err(Error::io(destination))?
            .len();
        if found != asset.size {
            std::fs::remove_file(destination).map_err(Error::io(destination))?;
            return Err(Error::Size {
                name: asset.name.clone(),
                expected: asset.size,
                found,
            });
        }
        Ok(())
    }
}
