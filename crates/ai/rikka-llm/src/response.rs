use serde::de::DeserializeOwned;

use crate::container::Container;
use crate::content::Content;
use crate::error::{Error, Result};
use crate::message::Message;
use crate::reasoning::Reasoning;
use crate::stop::Stop;
use crate::tool_use::ToolUse;
use rikka_tool::Usage;

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    id: String,
    model: String,
    content: Vec<Content>,
    stop: Stop,
    usage: Usage,
    context_tokens: u64,
    container: Option<Container>,
}

impl Response {
    pub(crate) fn new(
        id: String,
        model: String,
        content: Vec<Content>,
        stop: Stop,
        usage: Usage,
    ) -> Response {
        Response {
            id,
            model,
            content,
            stop,
            usage,
            context_tokens: usage.total(),
            container: None,
        }
    }

    pub(crate) fn with_context_tokens(mut self, tokens: Option<u64>) -> Response {
        if let Some(tokens) = tokens {
            self.context_tokens = tokens;
        }
        self
    }

    pub(crate) fn with_container(mut self, container: Option<Container>) -> Response {
        self.container = container;
        self
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    #[must_use]
    pub fn model(&self) -> &str {
        &self.model
    }

    #[must_use]
    pub fn content(&self) -> &[Content] {
        &self.content
    }

    #[must_use]
    pub fn stop(&self) -> &Stop {
        &self.stop
    }

    #[must_use]
    pub fn usage(&self) -> Usage {
        self.usage
    }

    #[must_use]
    pub fn context_tokens(&self) -> u64 {
        self.context_tokens
    }

    #[must_use]
    pub fn text(&self) -> String {
        Content::joined_text(&self.content)
    }

    pub fn tool_calls(&self) -> impl Iterator<Item = &ToolUse> {
        self.content.iter().filter_map(Content::as_tool_use)
    }

    pub fn reasoning(&self) -> impl Iterator<Item = &Reasoning> {
        self.content.iter().filter_map(Content::as_reasoning)
    }

    pub fn json<T: DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_str(&self.text()).map_err(|error| Error::Format(Box::new(error)))
    }

    #[must_use]
    pub fn message(&self) -> Message {
        self.clone().into_message()
    }

    #[must_use]
    pub fn into_message(self) -> Message {
        Message::assistant(self.content).with_container(self.container)
    }
}
