mod binding;
mod decode;
mod dialect;
mod encode;
mod hosted;
mod stream;
mod thread;

pub use dialect::MessagesDialect;
pub(crate) use hosted::part as hosted_part;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;

use rikka_net::HeaderMap;
use serde_json::Value;

use crate::assembler;
use crate::breakpoint::Placement;
use crate::error::{Error, Result};
use crate::failure::Failure;
use crate::headers;
use crate::messages::binding::Binding;
use crate::messages::encode::{Encoding, Room};
use crate::messages::hosted::{Caller, Hosting};
use crate::messages::thread::{Key, Lapse, Ledger, Recording, Step};
use crate::model::Model;
use crate::model_info::ModelInfo;
use crate::provider::{Call, Provider};
use crate::request::Request;
use crate::response::Response;
use crate::server_tool::ServerTool;
use crate::stream::Stream;
use crate::thinking_off::ThinkingOff;
use crate::transport::{Events, Transport};
use crate::vendor::Vendor;

const ITERATIONS_BETA: &str = "compact-2026-01-12";

type Betas = Arc<dyn Fn(&Request, &str) -> String + Send + Sync>;
type Delivery<'a, T> = Pin<Box<dyn Future<Output = Result<T, Failure>> + Send + 'a>>;

#[must_use]
pub struct Messages {
    transport: Transport,
    model: String,
    dialect: MessagesDialect,
    max_tokens: Option<u32>,
    listed_output: Option<u32>,
    thinking_off: ThinkingOff,
    server_tools: Vec<ServerTool>,
    programmatic_tools: bool,
    betas: Option<Betas>,
    shape: fn(&mut Value),
    threaded: bool,
}

impl Messages {
    pub fn new(transport: Transport, model: impl Into<String>) -> Messages {
        Messages {
            transport,
            model: model.into(),
            dialect: MessagesDialect::default(),
            max_tokens: None,
            listed_output: None,
            thinking_off: ThinkingOff::Disabled,
            server_tools: Vec::new(),
            programmatic_tools: false,
            betas: None,
            shape: |_| {},
            threaded: false,
        }
    }

    pub fn dialect(mut self, dialect: MessagesDialect) -> Self {
        self.dialect = dialect;
        self
    }

    pub fn max_tokens(mut self, tokens: Option<u32>) -> Self {
        self.max_tokens = tokens;
        self
    }

    pub fn listed(mut self, model: &ModelInfo) -> Self {
        self.listed_output = Some(model.output()).filter(|tokens| *tokens > 0);
        self.thinking_off = model.thinking_off();
        self.server_tools = model.server_tools().to_vec();
        self.programmatic_tools = model.programmatic_tools();
        self
    }

    pub fn betas(
        mut self,
        betas: impl Fn(&Request, &str) -> String + Send + Sync + 'static,
    ) -> Self {
        self.betas = Some(Arc::new(betas));
        self
    }

    pub fn shape(mut self, shape: fn(&mut Value)) -> Self {
        self.shape = shape;
        self
    }

    pub fn threaded(mut self) -> Self {
        self.threaded = true;
        self
    }

    pub fn build(self) -> Model {
        Model::new(Arc::new(self))
    }

    fn body<D: Deliver>(
        &self,
        request: &Request,
        model: &str,
        placement: Placement,
        binding: Binding,
    ) -> Result<Value> {
        let configured = model == self.model;
        let encoding = Encoding {
            room: Room::new(self.max_tokens, self.listed_output.filter(|_| configured)),
            stream: D::STREAM,
            dialect: self.dialect,
            placement,
            thinking_off: match configured {
                true => self.thinking_off,
                false => ThinkingOff::Disabled,
            },
            hosting: &self.hosting(request, model),
        };
        let mut body = encode::body(request, model, encoding)?;
        (self.shape)(&mut body);
        binding.apply(&mut body);
        Ok(body)
    }

    fn hosting(&self, request: &Request, model: &str) -> Hosting {
        let tools = match model == self.model {
            true => request
                .server_tools
                .iter()
                .copied()
                .filter(|tool| self.server_tools.contains(tool))
                .collect(),
            false => Vec::new(),
        };
        let caller = match self.programmatic_tools && request.parallel_tools {
            true => Caller::Code,
            false => Caller::Direct,
        };
        Hosting::new(tools, caller)
    }

    fn declared(&self, request: &Request, model: &str, binding: Binding) -> String {
        let mut betas = self
            .betas
            .as_ref()
            .map(|betas| betas(request, model))
            .unwrap_or_default();
        if !self.hosting(request, model).is_empty() {
            betas = with_beta(&betas, ITERATIONS_BETA);
        }
        if binding == Binding::Relaxed {
            betas = with_beta(&betas, binding::BETA);
        }
        betas
    }

    async fn deliver<D: Deliver>(
        &self,
        request: &Request,
        body: Value,
        betas: &str,
    ) -> Result<D::Output, Failure> {
        let headers = headers::beta(betas)?;
        D::deliver(&self.transport, body, request, &headers).await
    }

    async fn exchange<D: Deliver>(
        &self,
        request: &Request,
    ) -> Result<(D::Output, Option<Recording>)> {
        let conversation = request
            .cache_key
            .as_deref()
            .map(|conversation| Key::new(self.transport.endpoint(), conversation));
        let conversation = conversation.as_ref();
        let binding = Binding::of(conversation);
        let exchanged = match self.attempt::<D>(request, conversation, binding).await {
            Err(failure) if binding == Binding::Checked && binding::is_mismatch(&failure) => {
                self.attempt::<D>(request, conversation, Binding::relax(conversation))
                    .await
            }
            exchanged => exchanged,
        };
        exchanged.map_err(Error::from)
    }

    async fn attempt<D: Deliver>(
        &self,
        request: &Request,
        conversation: Option<&Key>,
        binding: Binding,
    ) -> Result<(D::Output, Option<Recording>), Failure> {
        let model = request.model.as_deref().unwrap_or(&self.model);
        let declared = self.declared(request, model, binding);
        let Some(key) = conversation
            .filter(|key| self.threaded && !key.is_unthreaded())
            .cloned()
        else {
            let body = self.body::<D>(request, model, Placement::Blocks, binding)?;
            return self.plain::<D>(request, body, &declared).await;
        };

        let encoded = || self.body::<D>(request, model, Placement::Automatic, binding);
        let body = encoded()?;
        let betas = with_beta(&declared, thread::BETA);
        let ledger = Ledger::new(&body, &betas);

        let (mut body, recovered) = match key.step(&ledger) {
            Step::Create => (body, false),
            Step::Continue(open) => {
                let continued = thread::continuation(body, open.from(), open.id());
                let sent = Instant::now();
                match self.deliver::<D>(request, continued, &betas).await {
                    Ok(output) => {
                        return Ok((output, Some(Recording::new(key, ledger, sent, false))));
                    }
                    Err(failure) => match thread::lapse(&failure) {
                        Some(Lapse::Stale) => (encoded()?, true),
                        Some(Lapse::Missing) if !open.is_recovered() => (encoded()?, true),
                        Some(Lapse::Missing | Lapse::Unsupported) => {
                            key.forsake();
                            return self.plain::<D>(request, encoded()?, &declared).await;
                        }
                        None => {
                            key.restore(open);
                            return Err(failure);
                        }
                    },
                }
            }
        };

        thread::creation(&mut body);
        let sent = Instant::now();
        match self.deliver::<D>(request, body, &betas).await {
            Ok(output) => Ok((output, Some(Recording::new(key, ledger, sent, recovered)))),
            Err(failure) if thread::lapse(&failure) == Some(Lapse::Unsupported) => {
                key.forsake();
                self.plain::<D>(request, encoded()?, &declared).await
            }
            Err(failure) => Err(failure),
        }
    }

    async fn plain<D: Deliver>(
        &self,
        request: &Request,
        body: Value,
        declared: &str,
    ) -> Result<(D::Output, Option<Recording>), Failure> {
        let output = self.deliver::<D>(request, body, declared).await?;
        Ok((output, None))
    }
}

fn with_beta(betas: &str, beta: &str) -> String {
    match betas.is_empty() {
        true => beta.to_owned(),
        false => format!("{betas},{beta}"),
    }
}

trait Deliver {
    type Output: Send;

    const STREAM: bool;

    fn deliver<'a>(
        transport: &'a Transport,
        body: Value,
        request: &'a Request,
        headers: &'a HeaderMap,
    ) -> Delivery<'a, Self::Output>;
}

struct Answer;

struct Streamed;

impl Deliver for Answer {
    type Output = Value;

    const STREAM: bool = false;

    fn deliver<'a>(
        transport: &'a Transport,
        body: Value,
        request: &'a Request,
        headers: &'a HeaderMap,
    ) -> Delivery<'a, Value> {
        Box::pin(transport.try_post(body, request, headers))
    }
}

impl Deliver for Streamed {
    type Output = Events;

    const STREAM: bool = true;

    fn deliver<'a>(
        transport: &'a Transport,
        body: Value,
        request: &'a Request,
        headers: &'a HeaderMap,
    ) -> Delivery<'a, Events> {
        Box::pin(transport.try_events(body, request, headers))
    }
}

impl Provider for Messages {
    fn vendor(&self) -> Vendor {
        self.dialect.vendor()
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn send<'a>(&'a self, request: &'a Request) -> Call<'a, Response> {
        Box::pin(async move {
            let (body, recording) = self.exchange::<Answer>(request).await?;
            let response = decode::response(&body, self.dialect.vendor())?;
            if let Some(recording) = recording {
                recording.record(&response);
            }
            Ok(response)
        })
    }

    fn stream<'a>(&'a self, request: &'a Request) -> Call<'a, Stream> {
        Box::pin(async move {
            let (frames, recording) = self.exchange::<Streamed>(request).await?;
            let stream = assembler::assemble(frames, stream::Assembler::new(self.dialect.vendor()));
            Ok(match recording {
                Some(recording) => thread::recorded(stream, recording),
                None => stream,
            })
        })
    }
}

impl std::fmt::Debug for Messages {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Messages")
            .field("transport", &self.transport)
            .field("model", &self.model)
            .field("dialect", &self.dialect)
            .field("max_tokens", &self.max_tokens)
            .field("threaded", &self.threaded)
            .finish_non_exhaustive()
    }
}
