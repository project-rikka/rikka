use std::fmt;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use rikka_net::blocking::{Client, RequestBuilder, Response};
use rikka_net::{HeaderMap, StatusCode, header};
use serde::{Deserialize, Serialize};

use crate::database::Database;
use crate::error::{Error, Result};

pub const DEFAULT_URL: &str =
    "https://raw.githubusercontent.com/Open-Wine-Components/umu-database/main/umu-database.csv";

const CACHE_FOLDER: &str = "windows";
const CACHE_FILE: &str = "umu-database.csv";
const VALIDATORS_EXTENSION: &str = "json";
const REFRESH_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_DOWNLOAD: usize = 32 * 1024 * 1024;

#[derive(Debug)]
pub enum Status {
    Current,
    NotModified,
    Updated,
    Stale(Error),
}

#[derive(Debug)]
pub struct Synced {
    pub database: Database,
    pub status: Status,
}

#[derive(Default, Serialize, Deserialize)]
struct Validators {
    etag: Option<String>,
    last_modified: Option<String>,
}

impl Validators {
    fn from_headers(headers: &HeaderMap) -> Validators {
        let text = |name| headers.get(name)?.to_str().ok().map(str::to_owned);
        Validators {
            etag: text(header::ETAG),
            last_modified: text(header::LAST_MODIFIED),
        }
    }
}

enum Fetched {
    Unchanged,
    Replaced(Database),
}

pub struct Source {
    path: PathBuf,
    url: String,
    refresh_interval: Duration,
    client: Client,
}

impl Source {
    pub fn new() -> Result<Source> {
        let paths = rikka_dirs::Paths::resolve()?;
        Ok(Source::at(
            paths.cache_dir().join(CACHE_FOLDER).join(CACHE_FILE),
        ))
    }

    #[must_use]
    pub fn at(path: impl Into<PathBuf>) -> Source {
        Source {
            path: path.into(),
            url: DEFAULT_URL.to_owned(),
            refresh_interval: REFRESH_INTERVAL,
            client: Client::new(),
        }
    }

    #[must_use]
    pub fn with_url(mut self, url: impl Into<String>) -> Source {
        self.url = url.into();
        self
    }

    #[must_use]
    pub fn with_refresh_interval(mut self, interval: Duration) -> Source {
        self.refresh_interval = interval;
        self
    }

    pub fn cached(&self) -> Result<Option<Database>> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(self.cache_error(source)),
        };
        match Database::parse(bytes) {
            Ok(database) => Ok(Some(database)),
            Err(error) => {
                tracing::warn!("ignored corrupt umu database cache: {error}");
                Ok(None)
            }
        }
    }

    pub fn refresh(&self) -> Result<Synced> {
        let Some(cached) = self.cached()? else {
            return Ok(Synced {
                database: self.download()?,
                status: Status::Updated,
            });
        };
        if self.is_recent() {
            return Ok(Synced {
                database: cached,
                status: Status::Current,
            });
        }
        let (database, status) = match self.revalidate() {
            Ok(Fetched::Replaced(database)) => (database, Status::Updated),
            Ok(Fetched::Unchanged) => (cached, Status::NotModified),
            Err(error) => {
                tracing::warn!("failed to refresh the umu database: {error}");
                (cached, Status::Stale(error))
            }
        };
        Ok(Synced { database, status })
    }

    fn download(&self) -> Result<Database> {
        let response = self.request(&Validators::default()).send()?;
        self.adopt(response)
    }

    fn revalidate(&self) -> Result<Fetched> {
        let response = self.request(&self.validators()).send()?;
        if response.status() == StatusCode::NOT_MODIFIED {
            self.mark_checked()?;
            return Ok(Fetched::Unchanged);
        }
        self.adopt(response).map(Fetched::Replaced)
    }

    fn request(&self, validators: &Validators) -> RequestBuilder {
        let mut request = self.client.get(&self.url).timeout(REQUEST_TIMEOUT);
        if let Some(etag) = &validators.etag {
            request = request.header(header::IF_NONE_MATCH, etag.as_str());
        }
        if let Some(modified) = &validators.last_modified {
            request = request.header(header::IF_MODIFIED_SINCE, modified.as_str());
        }
        request
    }

    fn adopt(&self, response: Response) -> Result<Database> {
        let response = response.error_for_status()?;
        let validators = Validators::from_headers(response.headers());
        let body = response.bytes_limited(MAX_DOWNLOAD)?;
        let database = Database::parse(&body)?;
        rikka_fs::replace(&self.path, &body).map_err(|source| self.cache_error(source))?;
        self.store_validators(&validators);
        Ok(database)
    }

    fn is_recent(&self) -> bool {
        fs::metadata(&self.path)
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .is_some_and(|age| age < self.refresh_interval)
    }

    fn mark_checked(&self) -> Result<()> {
        rikka_fs::set_modified(&self.path, SystemTime::now())
            .map_err(|source| self.cache_error(source))
    }

    fn validators_path(&self) -> PathBuf {
        self.path.with_extension(VALIDATORS_EXTENSION)
    }

    fn validators(&self) -> Validators {
        fs::read(self.validators_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn store_validators(&self, validators: &Validators) {
        let path = self.validators_path();
        let written = serde_json::to_vec(validators)
            .map_err(io::Error::other)
            .and_then(|bytes| rikka_fs::replace(&path, bytes));
        if let Err(error) = written {
            tracing::warn!("failed to save umu database validators: {error}");
        }
    }

    fn cache_error(&self, source: io::Error) -> Error {
        Error::Cache {
            path: self.path.clone(),
            source,
        }
    }
}

impl fmt::Debug for Source {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Source")
            .field("path", &self.path)
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}
