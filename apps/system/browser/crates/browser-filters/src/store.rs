use std::path::PathBuf;
use std::time::Duration;
use std::{fs, io};

use rikka_net::Client;

use crate::subscription::Subscription;

const FRESH: Duration = Duration::from_secs(24 * 60 * 60);
const LARGEST: usize = 32 * 1024 * 1024;
const RESOURCES: &str = "resources.json";
const RESOURCES_URL: &str =
    "https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json";

#[derive(Clone, Debug)]
pub struct FilterStore {
    folder: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lists {
    pub lists: Vec<(String, bool)>,
    pub resources: String,
}

impl FilterStore {
    #[must_use]
    pub fn new(folder: impl Into<PathBuf>) -> FilterStore {
        FilterStore {
            folder: folder.into(),
        }
    }

    pub fn read(&self, subscriptions: &[Subscription]) -> io::Result<Lists> {
        let mut lists = Vec::new();
        for subscription in subscriptions {
            if let Some(text) = self.kept(&file_of(subscription))? {
                lists.push((text, subscription.trusted));
            }
        }
        Ok(Lists {
            lists,
            resources: self.kept(RESOURCES)?.unwrap_or_default(),
        })
    }

    pub async fn refresh(self, client: Client, subscriptions: Vec<Subscription>) -> bool {
        let wanted: Vec<(String, &str)> = subscriptions
            .iter()
            .map(|subscription| (file_of(subscription), subscription.url))
            .chain([(RESOURCES.to_owned(), RESOURCES_URL)])
            .filter(|(file, _)| !self.is_fresh(file))
            .collect();
        let mut changed = false;
        for (file, url) in wanted {
            changed |= self.fetch(&client, &file, url).await;
        }
        changed
    }

    async fn fetch(&self, client: &Client, file: &str, url: &str) -> bool {
        let fetched = async {
            let response = client.get(url).send().await?.error_for_status().await?;
            response.bytes_limited(LARGEST).await
        };
        let bytes = match fetched.await {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!(%error, %url, "failed to fetch filter list");
                return false;
            }
        };
        let written = fs::create_dir_all(&self.folder)
            .and_then(|()| rikka_fs::replace(self.folder.join(file), &bytes));
        match written {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(%error, %file, "failed to keep filter list");
                false
            }
        }
    }

    fn is_fresh(&self, file: &str) -> bool {
        fs::metadata(self.folder.join(file))
            .and_then(|kept| kept.modified())
            .is_ok_and(|modified| modified.elapsed().is_ok_and(|age| age < FRESH))
    }

    fn kept(&self, file: &str) -> io::Result<Option<String>> {
        match fs::read(self.folder.join(file)) {
            Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }
}

fn file_of(subscription: &Subscription) -> String {
    format!("{}.txt", subscription.name)
}
