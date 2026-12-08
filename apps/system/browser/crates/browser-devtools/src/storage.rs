use std::collections::BTreeMap;
use std::future::Future;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::Result;
use crate::front::Front;
use crate::resources::ResourceKind;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageTraits {
    #[serde(default)]
    pub supports_add_item: bool,
    #[serde(default)]
    pub supports_remove_item: bool,
    #[serde(default)]
    pub supports_remove_all: bool,
    #[serde(default)]
    pub supports_remove_all_session_cookies: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StorageForm {
    pub kind: ResourceKind,
    pub actor: ActorId,
    pub hosts: BTreeMap<String, Vec<String>>,
    pub traits: StorageTraits,
}

impl StorageForm {
    #[must_use]
    pub fn from_resource(kind: ResourceKind, value: &Value) -> Option<StorageForm> {
        Some(StorageForm {
            kind,
            actor: ActorId::from(value.get("actor")?.as_str()?),
            hosts: value
                .get("hosts")
                .and_then(Value::as_object)
                .map(|hosts| {
                    hosts
                        .iter()
                        .map(|(host, names)| {
                            let names = names
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|name| name.as_str().map(str::to_owned))
                                .collect();
                            (host.clone(), names)
                        })
                        .collect()
                })
                .unwrap_or_default(),
            traits: value
                .get("traits")
                .and_then(|traits| serde_json::from_value(traits.clone()).ok())
                .unwrap_or(StorageTraits {
                    supports_add_item: false,
                    supports_remove_item: true,
                    supports_remove_all: true,
                    supports_remove_all_session_cookies: false,
                }),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Field {
    pub name: String,
    #[serde(default)]
    pub editable: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub private: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct StoreObjects {
    pub total: u64,
    pub offset: u64,
    pub rows: Vec<Map<String, Value>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoreEdit {
    pub host: String,
    pub field: String,
    pub old_value: String,
    pub new_value: String,
    pub row: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StorageFront(Front);

impl StorageFront {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> StorageFront {
        StorageFront(Front::new(client, actor))
    }

    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    pub fn objects(
        &self,
        host: &str,
        names: Option<Vec<String>>,
        offset: u64,
    ) -> impl Future<Output = Result<StoreObjects>> + Send + 'static + use<> {
        let reply = self.0.call::<Value>(
            "getStoreObjects",
            json!({
                "host": host,
                "names": names,
                "options": { "offset": offset, "size": 500, "sessionString": "Session" },
            }),
        );
        async move {
            let reply = reply.await?;
            Ok(StoreObjects {
                total: reply
                    .get("total")
                    .and_then(Value::as_u64)
                    .unwrap_or_default(),
                offset: reply
                    .get("offset")
                    .and_then(Value::as_u64)
                    .unwrap_or_default(),
                rows: reply
                    .get("data")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|row| row.as_object().cloned())
                    .collect(),
            })
        }
    }

    pub fn fields(
        &self,
        sub_type: Option<&str>,
    ) -> impl Future<Output = Result<Vec<Field>>> + Send + 'static + use<> {
        self.0
            .field("getFields", json!({ "subType": sub_type }), "value")
    }

    pub fn add(
        &self,
        guid: &str,
        host: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("addItem", json!({ "guid": guid, "host": host }))
    }

    pub fn edit(
        &self,
        edit: &StoreEdit,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "editItem",
            json!({
                "data": {
                    "host": edit.host,
                    "field": edit.field,
                    "oldValue": edit.old_value,
                    "newValue": edit.new_value,
                    "items": edit.row,
                }
            }),
        )
    }

    pub fn remove(
        &self,
        host: &str,
        name: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("removeItem", json!({ "host": host, "name": name }))
    }

    pub fn remove_all(
        &self,
        host: &str,
        domain: Option<&str>,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("removeAll", json!({ "host": host, "domain": domain }))
    }

    pub fn remove_session_cookies(
        &self,
        host: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "removeAllSessionCookies",
            json!({ "host": host, "domain": null }),
        )
    }

    pub fn remove_database(
        &self,
        host: &str,
        name: &str,
    ) -> impl Future<Output = Result<Value>> + Send + 'static + use<> {
        self.0
            .call("removeDatabase", json!({ "host": host, "name": name }))
    }
}
