use std::collections::BTreeSet;
use std::future::Future;
use std::time::Duration;

use rikka_llm::wire::{
    self, Completions, CompletionsDialect, Messages, MessagesDialect, Responses, ResponsesDialect,
    Transport,
};
use rikka_llm::{Error, Model, ModelInfo, Result};
use rikka_net::{HeaderMap, StatusCode, Url};
use serde_json::Value;

use crate::checkup::Checkup;
use crate::credentials::EndpointCredentials;
use crate::listing::{self, Listing, Page};
use crate::offered::Offered;
use crate::ollama::Ollama;

const COMPLETIONS: &str = "/chat/completions";
const RESPONSES: &str = "/responses";
const MODELS: &str = "/models";
const VERSIONED: &str = "/v1";
const MESSAGES: &str = "/v1/messages";
const VERSIONED_MODELS: &str = "/v1/models";
const OPENAI_HOST: &str = "api.openai.com";
const ANTHROPIC_HOST: &str = "api.anthropic.com";

const LISTING_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_PAGES: usize = 100;
const AFTER: &str = "after_id";

const PING: &str = "Reply with the single word OK.";
const PING_TOKENS: u32 = 16;

const UNLISTED: [StatusCode; 3] = [
    StatusCode::NOT_FOUND,
    StatusCode::METHOD_NOT_ALLOWED,
    StatusCode::NOT_IMPLEMENTED,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wire {
    #[default]
    Completions,
    Responses,
    Messages,
}

impl Wire {
    fn call(self) -> &'static str {
        match self {
            Wire::Completions => COMPLETIONS,
            Wire::Responses => RESPONSES,
            Wire::Messages => MESSAGES,
        }
    }

    fn models(self) -> &'static str {
        match self {
            Wire::Completions | Wire::Responses => MODELS,
            Wire::Messages => VERSIONED_MODELS,
        }
    }

    fn pasted(self) -> &'static [&'static str] {
        match self {
            Wire::Completions | Wire::Responses => &[COMPLETIONS, RESPONSES, MODELS],
            Wire::Messages => &[MESSAGES, VERSIONED_MODELS, VERSIONED],
        }
    }

    fn bare(self) -> &'static str {
        match self {
            Wire::Completions | Wire::Responses => VERSIONED,
            Wire::Messages => "",
        }
    }

    fn pages(self) -> bool {
        self == Wire::Messages
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Endpoint {
    base: String,
    #[serde(default)]
    wire: Wire,
}

impl Endpoint {
    pub fn new(base: &str, wire: Wire) -> Result<Endpoint> {
        Ok(Endpoint {
            base: normalized(base, wire)?,
            wire,
        })
    }

    #[must_use]
    pub fn base(&self) -> &str {
        &self.base
    }

    #[must_use]
    pub fn wire(&self) -> Wire {
        self.wire
    }

    pub fn connect(&self, credentials: &EndpointCredentials, model: &ModelInfo) -> Result<Model> {
        let id = model.id();
        if id.trim().is_empty() {
            return Err(Error::Rejected("no model was named".to_owned()));
        }
        let headers = credentials.signed(self.wire).json().build()?;
        let transport = Transport::new(self.under(self.wire.call())?, headers)?;
        Ok(match self.wire {
            Wire::Completions => Completions::new(transport, id, CompletionsDialect::Compatible)
                .legacy_max_tokens()
                .build(),
            Wire::Responses => Responses::new(transport, id, self.responses_dialect()).build(),
            Wire::Messages => Messages::new(transport, id)
                .dialect(self.messages_dialect())
                .listed(model)
                .build(),
        })
    }

    pub fn models(
        &self,
        credentials: &EndpointCredentials,
    ) -> impl Future<Output = Result<Listing>> + Send + 'static {
        let asked = self.under(self.wire.models()).and_then(|url| {
            Ok((
                url,
                credentials
                    .signed(self.wire)
                    .accept("application/json")
                    .build()?,
                credentials.signed(self.wire).json().build()?,
            ))
        });
        let root = self.ollama_root().map(str::to_owned);
        let pages = self.wire.pages();
        async move {
            let (url, headers, described) = asked?;
            let Listing::Models(models) = listed(url, headers, pages).await? else {
                return Ok(Listing::Unlisted);
            };
            let ollama = match root {
                Some(root) => Ollama::recognize(&root, described).await?,
                None => None,
            };
            Ok(Listing::Models(match ollama {
                Some(ollama) => ollama.described(models).await,
                None => models,
            }))
        }
    }

    pub fn check(
        &self,
        credentials: &EndpointCredentials,
        model: Option<&str>,
    ) -> impl Future<Output = Result<Checkup>> + Send + 'static {
        let listing = self.models(credentials);
        let pinged = model
            .map(str::trim)
            .filter(|model| !model.is_empty())
            .map(|model| {
                self.connect(credentials, &ModelInfo::new(model, model, 0, 0))
                    .map(|connected| (model.to_owned(), connected))
            })
            .transpose();
        async move {
            let listing = listing.await?;
            let Some((named, model)) = pinged? else {
                return Ok(Checkup::new(listing, None));
            };
            model
                .chat()
                .user(PING)
                .max_tokens(PING_TOKENS)
                .stream()
                .await?
                .response()
                .await?;
            Ok(Checkup::new(listing, Some(named)))
        }
    }

    fn responses_dialect(&self) -> ResponsesDialect {
        match self.is_hosted_by(OPENAI_HOST) {
            true => ResponsesDialect::OpenAi,
            false => ResponsesDialect::Compatible,
        }
    }

    fn messages_dialect(&self) -> MessagesDialect {
        match self.is_hosted_by(ANTHROPIC_HOST) {
            true => MessagesDialect::Anthropic,
            false => MessagesDialect::Compatible,
        }
    }

    fn is_hosted_by(&self, host: &str) -> bool {
        Url::parse(&self.base).is_ok_and(|url| url.host_str() == Some(host))
    }

    fn ollama_root(&self) -> Option<&str> {
        match self.wire {
            Wire::Completions | Wire::Responses => self.base.strip_suffix(VERSIONED),
            Wire::Messages => Url::parse(&self.base)
                .is_ok_and(|url| url.path().trim_matches('/').is_empty())
                .then_some(self.base.as_str()),
        }
    }

    fn under(&self, path: &str) -> Result<Url> {
        wire::endpoint_under(&self.base, path)
    }
}

async fn listed(url: Url, headers: HeaderMap, pages: bool) -> Result<Listing> {
    let client = wire::client(LISTING_TIMEOUT, CONNECT_TIMEOUT)?;
    let mut models: Vec<Offered> = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut page = url.clone();
        if let Some(after) = &after {
            page.query_pairs_mut().append_pair(AFTER, after);
        }
        let sent = client
            .get(page)
            .headers(headers.clone())
            .send()
            .await
            .map_err(wire::translate)?;
        let answered = match sent.error_for_status().await {
            Ok(answered) => answered,
            Err(refused)
                if after.is_none()
                    && refused
                        .status()
                        .is_some_and(|status| UNLISTED.contains(&status)) =>
            {
                return Ok(Listing::Unlisted);
            }
            Err(refused) => return Err(wire::translate(refused)),
        };
        let body: Value = answered.json().await.map_err(wire::translate)?;
        let Page {
            models: listed,
            after: next,
        } = listing::read(&body)?;
        models.extend(listed);
        match next.filter(|next| pages && after.as_ref() != Some(next)) {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let mut seen = BTreeSet::new();
    models.retain(|offered| seen.insert(offered.id().to_owned()));
    Ok(Listing::Models(models))
}

fn normalized(typed: &str, wire: Wire) -> Result<String> {
    let typed = typed.trim();
    let invalid = || Error::InvalidEndpoint(typed.to_owned());
    let mut url = Url::parse(typed).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none_or(str::is_empty)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid());
    }
    url.set_query(None);
    url.set_fragment(None);

    let mut path = url.path().trim_end_matches('/');
    if let Some(stripped) = wire
        .pasted()
        .iter()
        .find_map(|suffix| path.strip_suffix(suffix))
    {
        path = stripped.trim_end_matches('/');
    }
    let path = match path {
        "" => wire.bare().to_owned(),
        kept => kept.to_owned(),
    };
    url.set_path(&path);
    Ok(url.as_str().trim_end_matches('/').to_owned())
}
