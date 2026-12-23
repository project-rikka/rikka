use std::sync::Arc;

use rikka_tool::{Function, Reply, Schema, Tool};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub(crate) const GUIDE: &str = "Guide";

const TOPICS: &str = "topics";

/// Reference text kept out of the tool descriptions and read on demand.
#[derive(Clone, Copy, Debug)]
pub struct Guide {
    pub topic: &'static str,
    pub about: &'static str,
    pub document: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Chapter {
    pub(crate) topic: String,
    pub(crate) about: String,
    pub(crate) text: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Handbook {
    chapters: Arc<[Chapter]>,
}

impl Handbook {
    pub(crate) fn new(chapters: &[Chapter]) -> Handbook {
        Handbook {
            chapters: Arc::from(chapters),
        }
    }

    pub(crate) fn chapters(&self) -> &[Chapter] {
        &self.chapters
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.chapters.is_empty()
    }

    pub(crate) fn description(&self) -> String {
        let topics: String = self
            .chapters
            .iter()
            .map(|chapter| format!("\n- `{}`: {}", chapter.topic, chapter.about))
            .collect();
        format!("Reads the reference for the topics a task needs, once each:{topics}")
    }

    pub(crate) fn schema(&self) -> Value {
        let topics = self.chapters.iter().map(|chapter| chapter.topic.as_str());
        Schema::object()
            .param(TOPICS, Schema::array(Schema::string().enumerate(topics)))
            .into_value()
    }

    pub(crate) fn into_function(self, declared: Tool) -> Function {
        Function::new(declared, move |input: Value| {
            let read = match &input {
                Value::Object(arguments) => self.read(arguments),
                _ => self.read(&Map::new()),
            };
            async move { read }
        })
    }

    pub(crate) fn read(&self, arguments: &Map<String, Value>) -> Result<Reply, String> {
        let known = || {
            self.chapters
                .iter()
                .map(|chapter| chapter.topic.as_str())
                .collect::<Vec<&str>>()
                .join(", ")
        };
        let topics: Vec<&str> = arguments
            .get(TOPICS)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if topics.is_empty() {
            return Err(format!("`{TOPICS}` lists one or more of {}", known()));
        }
        let texts = topics
            .iter()
            .map(|topic| {
                self.chapters
                    .iter()
                    .find(|chapter| chapter.topic == *topic)
                    .map(|chapter| chapter.text.as_str())
                    .ok_or_else(|| {
                        format!("there is no topic \"{topic}\"; the topics are {}", known())
                    })
            })
            .collect::<Result<Vec<&str>, String>>()?;
        Ok(Reply::new(texts.join("\n\n")))
    }
}
