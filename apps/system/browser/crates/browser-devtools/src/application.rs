use std::future::Future;

use serde_json::{Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::Result;
use crate::front::Front;

#[derive(Clone, Debug, PartialEq)]
pub struct ManifestFront(Front);

impl ManifestFront {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> ManifestFront {
        ManifestFront(Front::new(client, actor))
    }

    pub fn fetch(&self) -> impl Future<Output = Result<Value>> + Send + 'static + use<> {
        self.0.call("fetchCanonicalManifest", json!({}))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ServiceWorkerRegistration(Front);

impl ServiceWorkerRegistration {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> ServiceWorkerRegistration {
        ServiceWorkerRegistration(Front::new(client, actor))
    }

    pub fn start(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("start", json!({}))
    }

    pub fn unregister(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("unregister", json!({}))
    }

    pub fn push(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("push", json!({}))
    }

    pub fn push_subscription(
        &self,
    ) -> impl Future<Output = Result<Option<Value>>> + Send + 'static + use<> {
        self.0
            .field("getPushSubscription", json!({}), "subscription")
    }
}
