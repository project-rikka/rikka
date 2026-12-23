use std::path::Path;
use std::sync::Arc;

use base64::Engine;
use futures_channel::mpsc::UnboundedReceiver;
use futures_channel::oneshot;
use serde_json::{Value, json};

use crate::cdp::{Cdp, DevtoolsEvent};
use crate::error::{Error, Result};
use crate::session::handle::Session;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageSource {
    pub uri: String,
    pub mime_type: String,
    pub text: String,
}

#[derive(Debug)]
pub struct Devtools {
    page: Inspection,
}

impl Devtools {
    #[must_use]
    pub fn session(&self) -> &str {
        &self.page.session
    }

    pub async fn call(&self, method: &str, params: Value) -> Result<Value> {
        self.page.ask(method, params).await
    }

    pub async fn call_in(&self, session: &str, method: &str, params: Value) -> Result<Value> {
        self.page.cdp.ask(Some(session), method, params).await
    }
}

#[derive(Debug)]
pub(crate) struct Inspection {
    cdp: Arc<Cdp>,
    session: String,
}

impl Inspection {
    pub(crate) async fn ask(&self, method: &str, params: Value) -> Result<Value> {
        self.cdp.ask(Some(&self.session), method, params).await
    }
}

impl Drop for Inspection {
    fn drop(&mut self) {
        self.cdp.call(
            None,
            "Target.detachFromTarget",
            json!({ "sessionId": self.session }),
            |outcome| {
                if let Err(error) = outcome {
                    tracing::debug!(%error, "page left before its inspection ended");
                }
            },
        );
    }
}

fn text(value: &mut Value) -> Result<String> {
    match value.take() {
        Value::String(text) => Ok(text),
        other => Err(Error::Malformed(other.to_string())),
    }
}

impl Session {
    pub(crate) async fn inspect(&self) -> Result<Inspection> {
        let (sender, target) = oneshot::channel();
        self.order_with(move |_, _, target| {
            let _ = sender.send(target.to_owned());
        });
        let target = target.await.map_err(|_| Error::Closed)?;
        let cdp = Arc::clone(&self.runtime().0.cdp);
        let mut attached = cdp
            .ask(
                None,
                "Target.attachToTarget",
                json!({ "targetId": target, "flatten": true }),
            )
            .await?;
        Ok(Inspection {
            cdp,
            session: text(&mut attached["sessionId"])?,
        })
    }

    pub async fn devtools(&self) -> Result<(Devtools, UnboundedReceiver<DevtoolsEvent>)> {
        let page = self.inspect().await?;
        let events = page.cdp.follow(&page.session);
        Ok((Devtools { page }, events))
    }

    pub async fn source(&self) -> Result<PageSource> {
        let page = self.inspect().await?;
        page.ask("Page.enable", json!({})).await?;
        let mut tree = page.ask("Page.getResourceTree", json!({})).await?;
        let mut frame = tree["frameTree"]["frame"].take();
        let mut content = page
            .ask(
                "Page.getResourceContent",
                json!({ "frameId": frame["id"], "url": frame["url"] }),
            )
            .await?;
        if content["base64Encoded"] == true {
            return Err(Error::Malformed("the page is not text".to_owned()));
        }
        Ok(PageSource {
            uri: text(&mut frame["url"])?,
            mime_type: text(&mut frame["mimeType"])?,
            text: text(&mut content["content"])?,
        })
    }

    pub async fn print_to_pdf(&self, path: impl AsRef<Path>) -> Result<()> {
        let printed = self
            .inspect()
            .await?
            .ask(
                "Page.printToPDF",
                json!({ "printBackground": true, "preferCSSPageSize": true }),
            )
            .await?;
        let document = base64::engine::general_purpose::STANDARD
            .decode(printed["data"].as_str().unwrap_or_default())
            .map_err(|error| Error::Malformed(error.to_string()))?;
        std::fs::write(path, document).map_err(Error::Write)
    }
}
