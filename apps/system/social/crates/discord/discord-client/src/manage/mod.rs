mod channels;
mod community;
mod expressions;
mod hooks;
mod members;
mod mfa;
mod notify;
mod preloaded;
mod roles;
mod space;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use discord_core::ImageUpload;
use rikka_net::Method;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::client::Client;
use crate::error::{Error, Result};
use crate::rest::Request;

impl Client {
    /// Sends one request shaped by `shape` and turns the JSON reply into `T`.
    pub(super) async fn exchange<W, T, S, R>(
        &self,
        method: Method,
        path: String,
        shape: S,
        read: R,
    ) -> discord_core::Result<T>
    where
        W: DeserializeOwned,
        T: Send + 'static,
        S: for<'a> FnOnce(Request<'a>) -> Request<'a> + Send + 'static,
        R: FnOnce(W) -> Result<T> + Send + 'static,
    {
        self.work(move |session| async move {
            let reply: W = shape(session.rest().request(method, path)).parse().await?;
            read(reply)
        })
        .await
    }

    /// Gets `path` and turns the JSON reply into `T`.
    pub(super) async fn fetch<W, T>(
        &self,
        path: String,
        read: impl FnOnce(W) -> T + Send + 'static,
    ) -> discord_core::Result<T>
    where
        W: DeserializeOwned,
        T: Send + 'static,
    {
        self.exchange(
            Method::GET,
            path,
            |request| request,
            move |reply| Ok(read(reply)),
        )
        .await
    }

    /// Sends `body` to `path` and turns the JSON reply into `T`.
    pub(super) async fn submit<W, T>(
        &self,
        method: Method,
        path: String,
        body: Value,
        read: impl FnOnce(W) -> T + Send + 'static,
    ) -> discord_core::Result<T>
    where
        W: DeserializeOwned,
        T: Send + 'static,
    {
        self.exchange(
            method,
            path,
            move |request| request.json(body),
            move |reply| Ok(read(reply)),
        )
        .await
    }

    /// Sends one request shaped by `shape` and ignores the reply.
    pub(super) async fn act<S>(
        &self,
        method: Method,
        path: String,
        shape: S,
    ) -> discord_core::Result<()>
    where
        S: for<'a> FnOnce(Request<'a>) -> Request<'a> + Send + 'static,
    {
        self.work(
            move |session| async move { shape(session.rest().request(method, path)).done().await },
        )
        .await
    }

    /// Sends `body` to `path` and ignores the reply.
    pub(super) async fn command(
        &self,
        method: Method,
        path: String,
        body: Value,
    ) -> discord_core::Result<()> {
        self.act(method, path, move |request| request.json(body))
            .await
    }

    /// Deletes `path`.
    pub(super) async fn remove(&self, path: String) -> discord_core::Result<()> {
        self.act(Method::DELETE, path, |request| request).await
    }
}

fn data_uri(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}

fn image(image: Option<&ImageUpload>) -> Value {
    image.map_or(Value::Null, |image| {
        Value::String(data_uri(&image.mime, &image.bytes))
    })
}

fn iso(millis: Option<i64>) -> Result<Value> {
    let Some(millis) = millis else {
        return Ok(Value::Null);
    };
    let instant = jiff::Timestamp::from_millisecond(millis).map_err(Error::unreadable)?;
    Ok(Value::String(instant.to_string()))
}

fn snowflakes<T: ToString>(ids: &[T]) -> Value {
    Value::Array(ids.iter().map(|id| Value::String(id.to_string())).collect())
}

fn edits_body<E>(edits: &[E], entry: fn(&E) -> (&'static str, Value)) -> Value {
    Value::Object(
        edits
            .iter()
            .map(|edit| {
                let (key, value) = entry(edit);
                (key.to_owned(), value)
            })
            .collect(),
    )
}
