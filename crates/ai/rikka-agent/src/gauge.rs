use std::io;

use rikka_llm::{Content, Message, Output, Request};
use serde_json::Value;

const BYTES_PER_TOKEN: u64 = 4;

const PICTURE: u64 = 2_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Gauge {
    counted: u64,
    at: usize,
}

impl Gauge {
    pub(crate) fn counted(counted: u64, at: usize) -> Gauge {
        Gauge { counted, at }
    }

    pub(crate) fn reading(&self, request: &Request) -> u64 {
        let messages = request.messages();
        match self.counted {
            0 => padded(guessed(messages) + framing(request)),
            counted => counted + padded(guessed(&messages[self.at.min(messages.len())..])),
        }
    }
}

fn padded(tokens: u64) -> u64 {
    tokens.saturating_mul(4).div_ceil(3)
}

fn guessed(messages: &[Message]) -> u64 {
    messages
        .iter()
        .flat_map(Message::content)
        .map(|content| match content {
            Content::Text(text) => estimate_tokens(text.as_str()),
            Content::Reasoning(reasoning) => estimate_tokens(reasoning.text()),
            Content::ToolUse(call) => {
                estimate_tokens(call.name()) + estimate_json_tokens(call.input())
            }
            Content::ToolResult(result) => result
                .output()
                .iter()
                .map(|output| match output {
                    Output::Text(text) | Output::Reference(text) => estimate_tokens(text),
                    Output::Image(_) => PICTURE,
                })
                .sum(),
            Content::Image(_) | Content::Document(_) => PICTURE,
            Content::Hosted(hosted) => match hosted.part().caller() {
                Some(_) => 0,
                None => (hosted.bytes() as u64).div_ceil(BYTES_PER_TOKEN),
            },
            _ => 0,
        })
        .sum()
}

fn framing(request: &Request) -> u64 {
    let system: u64 = request
        .system()
        .iter()
        .map(|text| estimate_tokens(text.as_str()))
        .sum();
    let tools: u64 = request
        .tools()
        .iter()
        .filter(|tool| !tool.is_deferred())
        .map(|tool| {
            estimate_tokens(tool.name())
                + estimate_tokens(tool.description())
                + estimate_json_tokens(tool.schema())
        })
        .sum();
    system + tools
}

fn estimate_tokens(text: &str) -> u64 {
    (text.len() as u64).div_ceil(BYTES_PER_TOKEN)
}

fn estimate_json_tokens(value: &Value) -> u64 {
    let mut length = Length(0);
    match serde_json::to_writer(&mut length, value) {
        Ok(()) => length.0.div_ceil(BYTES_PER_TOKEN),
        Err(error) => unreachable!("a JSON value always serializes: {error}"),
    }
}

struct Length(u64);

impl io::Write for Length {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
