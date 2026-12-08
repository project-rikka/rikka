use std::future::Future;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::{Error, Result};

#[derive(Clone, Debug)]
pub struct Front {
    client: Client,
    actor: ActorId,
}

impl PartialEq for Front {
    fn eq(&self, other: &Front) -> bool {
        self.actor == other.actor
    }
}

impl Front {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> Front {
        Front {
            client: client.clone(),
            actor,
        }
    }

    #[must_use]
    pub fn actor(&self) -> &ActorId {
        &self.actor
    }

    #[must_use]
    pub fn client(&self) -> &Client {
        &self.client
    }

    pub fn call<T>(
        &self,
        kind: &str,
        args: Value,
    ) -> impl Future<Output = Result<T>> + Send + 'static + use<T>
    where
        T: DeserializeOwned + Send + 'static,
    {
        self.client.request(&self.actor, kind, args)
    }

    pub fn field<T>(
        &self,
        kind: &str,
        args: Value,
        field: &'static str,
    ) -> impl Future<Output = Result<T>> + Send + 'static + use<T>
    where
        T: DeserializeOwned + Send + 'static,
    {
        let reply = self.call::<Value>(kind, args);
        let actor = self.actor.clone();
        async move {
            let mut reply = reply.await?;
            let value = reply.get_mut(field).map(Value::take).unwrap_or(Value::Null);
            serde_json::from_value(value).map_err(|error| Error::malformed(&actor, error))
        }
    }

    pub fn done(
        &self,
        kind: &str,
        args: Value,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        let reply = self.call::<Value>(kind, args);
        async move { reply.await.map(drop) }
    }

    pub fn tell(&self, kind: &str, args: Value) {
        self.client.tell(&self.actor, kind, args);
    }

    pub fn release(&self) {
        self.tell("release", json!({}));
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LongString {
    Short(String),
    Long {
        actor: ActorId,
        length: u64,
        initial: String,
    },
}

impl Default for LongString {
    fn default() -> LongString {
        LongString::Short(String::new())
    }
}

impl LongString {
    #[must_use]
    pub fn initial(&self) -> &str {
        match self {
            LongString::Short(text) => text,
            LongString::Long { initial, .. } => initial,
        }
    }

    #[must_use]
    pub fn length(&self) -> u64 {
        match self {
            LongString::Short(text) => text.encode_utf16().count() as u64,
            LongString::Long { length, .. } => *length,
        }
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        matches!(self, LongString::Short(_))
    }

    pub fn fetch(
        &self,
        client: &Client,
    ) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        let request = match self {
            LongString::Short(text) => Err(text.clone()),
            LongString::Long { actor, length, .. } => Ok(Front::new(client, actor.clone())
                .field::<String>(
                    "substring",
                    json!({ "start": 0, "end": length }),
                    "substring",
                )),
        };
        async move {
            match request {
                Err(text) => Ok(text),
                Ok(reply) => reply.await,
            }
        }
    }

    pub(crate) fn from_value(value: &Value) -> Option<LongString> {
        match value {
            Value::String(text) => Some(LongString::Short(text.clone())),
            Value::Object(fields)
                if fields.get("type").and_then(Value::as_str) == Some("longString") =>
            {
                Some(LongString::Long {
                    actor: fields.get("actor")?.as_str().map(ActorId::from)?,
                    length: fields
                        .get("length")
                        .and_then(Value::as_u64)
                        .unwrap_or_default(),
                    initial: fields
                        .get("initial")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                })
            }
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for LongString {
    fn deserialize<D: Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<LongString, D::Error> {
        let value = Value::deserialize(deserializer)?;
        match value {
            Value::Null => Ok(LongString::default()),
            value => LongString::from_value(&value)
                .ok_or_else(|| serde::de::Error::custom("expected a string or a long string grip")),
        }
    }
}
