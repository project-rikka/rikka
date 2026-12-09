use std::future::Future;
use std::pin::Pin;

use serde_json::json;
use tokio::sync::mpsc;

use crate::protocol::{Message, RequestId, Revision, method};

const ARRIVALS_QUEUED: usize = 64;

pub type Sending<'a> = Pin<Box<dyn Future<Output = Result<(), LinkError>> + Send + 'a>>;

pub trait Link: Send + Sync + 'static {
    fn send<'a>(&'a self, message: &'a Message) -> Sending<'a>;

    fn cancel<'a>(&'a self, request: &'a RequestId, reason: &'a str) -> Sending<'a> {
        let cancelled = Message::notification(
            method::CANCELLED,
            Some(json!({ "requestId": request, "reason": reason })),
        );
        Box::pin(async move { self.send(&cancelled).await })
    }

    fn negotiated(&self, _revision: Revision) {}

    fn listen(&self) {}
}

#[derive(Debug)]
pub enum Arrival {
    Message(Message),
    Lost { request: RequestId, reason: String },
}

pub type Arrivals = mpsc::Receiver<Arrival>;

#[must_use]
pub fn arrivals() -> (mpsc::Sender<Arrival>, Arrivals) {
    mpsc::channel(ARRIVALS_QUEUED)
}

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("failed to reach the server")]
    Io(#[source] std::io::Error),

    #[error("failed to encode the message")]
    Encode(#[source] serde_json::Error),

    #[error(transparent)]
    Transport(Box<dyn std::error::Error + Send + Sync>),
}

impl LinkError {
    #[must_use]
    pub fn transport(error: impl std::error::Error + Send + Sync + 'static) -> LinkError {
        LinkError::Transport(Box::new(error))
    }

    #[must_use]
    pub fn downcast_ref<E: std::error::Error + 'static>(&self) -> Option<&E> {
        match self {
            LinkError::Transport(error) => error.downcast_ref(),
            _ => None,
        }
    }
}
