use std::fmt;
use std::time::Duration;

use rikka_seam::{Payload, Reply, SeamClient, SeamError, Version};
use rikka_types::Redacted;
use serde::{Deserialize, Serialize};

use crate::protocol::Protocol;

pub const PROTOCOL: Protocol = Protocol::new("rikka.activation", Version::new(1, 0));
pub const CAPABILITY: &str = PROTOCOL.capability();
pub const VERSION: Version = PROTOCOL.version();

pub const MINT: &str = "mint";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivationRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
}

impl ActivationRequest {
    #[must_use]
    pub fn new(app_id: impl Into<String>) -> Self {
        Self {
            app_id: Some(app_id.into()),
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivationToken {
    pub token: String,
}

impl fmt::Debug for ActivationToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ActivationToken")
            .field("token", &Redacted)
            .finish()
    }
}

#[derive(Clone, Debug)]
pub struct ActivationClient {
    seam: SeamClient,
}

impl ActivationClient {
    #[must_use]
    pub fn new(seam: SeamClient) -> Self {
        Self { seam }
    }

    pub fn mint(&self, app_id: impl Into<String>) -> Reply {
        PROTOCOL.call_with(&self.seam, MINT, &ActivationRequest::new(app_id))
    }

    pub fn mint_unattributed(&self) -> Minting {
        Minting(PROTOCOL.call_with(&self.seam, MINT, &ActivationRequest::default()))
    }
}

#[derive(Debug)]
#[must_use = "a minted token is useless unless waited for"]
pub struct Minting(Reply);

impl Minting {
    pub async fn wait(self, timeout: Duration) -> Option<String> {
        match tokio::time::timeout(timeout, self.0).await {
            Ok(answer) => minted_token(answer),
            Err(_) => timed_out(),
        }
    }

    pub fn blocking_wait(self, timeout: Duration) -> Option<String> {
        match rikka_worker::block_on_timeout(self.0, timeout) {
            Some(answer) => minted_token(answer),
            None => timed_out(),
        }
    }
}

fn minted_token(answer: Result<Payload, SeamError>) -> Option<String> {
    answer
        .inspect_err(|error| tracing::debug!("failed to get an activation token: {error}"))
        .ok()?
        .decode::<ActivationToken>()
        .ok()
        .map(|minted| minted.token)
        .filter(|token| !token.is_empty())
}

fn timed_out() -> Option<String> {
    tracing::debug!("timed out waiting for an activation token");
    None
}
