use std::sync::Arc;

use futures_channel::mpsc::UnboundedReceiver;
use rikka_engine_protocol::messages::{Preconnect, to_engine};

use crate::error::Result;
use crate::preferences::Preferences;
use crate::runtime::builder::RuntimeBuilder;
use crate::runtime::core::RuntimeCore;
use crate::runtime::event::RuntimeEvent;
use crate::session::{Session, SessionSettings};
use crate::storage::Partition;

#[derive(Clone, Debug)]
pub struct Runtime(pub(crate) Arc<RuntimeCore>);

impl PartialEq for Runtime {
    fn eq(&self, other: &Runtime) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Runtime {}

impl Runtime {
    pub fn builder() -> RuntimeBuilder {
        RuntimeBuilder::default()
    }

    #[must_use]
    pub fn events(&self) -> Option<UnboundedReceiver<RuntimeEvent>> {
        self.0.outbox.open()
    }

    pub fn session(&self, settings: SessionSettings) -> Result<Session> {
        RuntimeCore::session(&self.0, settings)
    }

    pub fn set_preferences(&self, preferences: &Preferences) {
        for message in preferences.messages() {
            self.send(message);
        }
    }

    pub async fn user_agent(&self) -> Result<String> {
        let version = self
            .0
            .cdp
            .ask(None, "Browser.getVersion", serde_json::json!({}))
            .await?;
        Ok(version["userAgent"].as_str().unwrap_or_default().to_owned())
    }

    pub fn preconnect(&self, partition: Partition, uri: impl Into<String>) {
        self.send(to_engine::Message::Preconnect(Preconnect {
            url: uri.into(),
            incognito: partition.is_private(),
        }));
    }

    #[must_use]
    pub fn is_running(&self) -> bool {
        self.0.is_running()
    }

    #[must_use]
    pub fn is_ephemeral(&self) -> bool {
        self.0.ephemeral
    }

    pub(crate) fn send(&self, message: to_engine::Message) {
        self.0.gate.send(message);
    }
}
