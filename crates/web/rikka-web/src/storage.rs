use std::time::{SystemTime, UNIX_EPOCH};

use futures_channel::oneshot;
use rikka_engine_protocol::messages::{self as wire, ClearData, ListPermissions, to_engine};
use serde::Deserialize;
use serde_json::json;

use crate::error::{Error, Result};
use crate::preferences::PermissionState;
use crate::runtime::Runtime;
use crate::runtime::core::Reply;
use crate::session::Session;
use crate::session::inspection::Inspection;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Partition {
    #[default]
    Regular,
    Private,
}

impl Partition {
    pub(crate) fn is_private(self) -> bool {
        self == Partition::Private
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ClearKinds {
    pub cookies: bool,
    pub storage: bool,
    pub cache: bool,
    pub history: bool,
    pub permissions: bool,
    pub form_data: bool,
}

impl ClearKinds {
    pub const SITE_DATA: ClearKinds = ClearKinds {
        cookies: true,
        storage: true,
        cache: true,
        history: false,
        permissions: false,
        form_data: false,
    };
}

#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clear {
    kinds: ClearKinds,
    from: SystemTime,
    to: SystemTime,
    site: Option<String>,
    partition: Partition,
}

impl Clear {
    pub fn new(kinds: ClearKinds) -> Clear {
        Clear {
            kinds,
            from: UNIX_EPOCH,
            to: SystemTime::now(),
            site: None,
            partition: Partition::Regular,
        }
    }

    pub fn partition(mut self, partition: Partition) -> Clear {
        self.partition = partition;
        self
    }

    pub fn between(mut self, from: SystemTime, to: SystemTime) -> Clear {
        (self.from, self.to) = (from, to);
        self
    }

    pub fn site(mut self, host: impl Into<String>) -> Clear {
        self.site = Some(host.into());
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SitePermission {
    pub name: String,
    pub origin: String,
    pub state: PermissionState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SiteData {
    pub cookies: usize,
    pub usage: u64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cookie {
    pub name: String,
    pub value: String,
    #[serde(rename = "domain")]
    pub host: String,
    pub path: String,
    pub expires: f64,
    pub http_only: bool,
    pub secure: bool,
}

#[derive(Deserialize)]
struct Cookies {
    cookies: Vec<Cookie>,
}

#[derive(Deserialize)]
struct Usage {
    usage: f64,
}

impl Runtime {
    pub async fn clear(&self, clear: Clear) -> Result<()> {
        let (sender, cleared) = oneshot::channel();
        let (from, to) = (millis(clear.from)?, millis(clear.to)?);
        self.0.ask(Reply::Cleared(sender), |request| {
            to_engine::Message::ClearData(ClearData {
                request,
                from,
                to,
                site: clear.site.unwrap_or_default(),
                cookies: clear.kinds.cookies,
                storage: clear.kinds.storage,
                cache: clear.kinds.cache,
                history: clear.kinds.history,
                permissions: clear.kinds.permissions,
                form_data: clear.kinds.form_data,
                incognito: clear.partition.is_private(),
            })
        });
        cleared.await.map_err(|_| Error::EngineExited)
    }

    pub async fn permissions(&self, partition: Partition) -> Result<Vec<SitePermission>> {
        let (sender, listed) = oneshot::channel();
        self.0.ask(Reply::Permissions(sender), |request| {
            to_engine::Message::ListPermissions(ListPermissions {
                request,
                incognito: partition.is_private(),
            })
        });
        let listed = listed.await.map_err(|_| Error::EngineExited)?;
        Ok(listed
            .entries
            .into_iter()
            .map(|entry| SitePermission {
                state: match entry.permission() {
                    wire::Permission::Allow => PermissionState::Allow,
                    wire::Permission::Block => PermissionState::Block,
                    wire::Permission::Ask | wire::Permission::Unspecified => PermissionState::Ask,
                },
                name: entry.name,
                origin: entry.origin,
            })
            .collect())
    }

    pub fn set_permission(
        &self,
        partition: Partition,
        name: impl Into<String>,
        origin: impl Into<String>,
        state: Option<PermissionState>,
    ) {
        self.send(to_engine::Message::SetPermission(wire::SetPermission {
            name: name.into(),
            origin: origin.into(),
            permission: state
                .map_or(wire::Permission::Unspecified, PermissionState::wire)
                .into(),
            incognito: partition.is_private(),
        }));
    }
}

impl Session {
    pub async fn cookies(&self, uri: &str) -> Result<Vec<Cookie>> {
        let uri = match uri.contains("://") {
            true => uri.to_owned(),
            false => format!("https://{uri}/"),
        };
        cookies_of(&self.inspect().await?, &uri).await
    }

    pub async fn site_data(&self, origin: &str) -> Result<SiteData> {
        let page = self.inspect().await?;
        let usage = page
            .ask("Storage.getUsageAndQuota", json!({ "origin": origin }))
            .await?;
        let usage: Usage =
            serde_json::from_value(usage).map_err(|error| Error::Malformed(error.to_string()))?;
        Ok(SiteData {
            cookies: cookies_of(&page, origin).await?.len(),
            usage: usage.usage as u64,
        })
    }
}

async fn cookies_of(page: &Inspection, uri: &str) -> Result<Vec<Cookie>> {
    let cookies = page
        .ask("Network.getCookies", json!({ "urls": [uri] }))
        .await?;
    serde_json::from_value::<Cookies>(cookies)
        .map(|cookies| cookies.cookies)
        .map_err(|error| Error::Malformed(error.to_string()))
}

fn millis(time: SystemTime) -> Result<i64> {
    let since = time
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::BeforeEpoch)?;
    Ok(i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}
