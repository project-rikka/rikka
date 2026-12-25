use std::fmt::Write;

use ade_web::{Error as WebError, Found, Freshness, Query, Web};
use rikka_agent::{Function, Reply};
use rikka_llm::{Tool, Value};
use rikka_prompt::{Facts, Prompt};
use serde::Deserialize;

use crate::error::{Error, Result};

const KEYLESS: &str = "the web cannot be searched, because no Brave Search API key is set. Tell \
     the person to add one in ADE's settings under \"Web search\"; until then, read addresses \
     you know";

#[derive(Debug, Deserialize)]
struct Args {
    query: String,
    #[serde(default)]
    freshness: Option<String>,
}

pub(crate) fn declare(web: &Web, prompt: &Prompt, facts: &Facts) -> Result<Function> {
    let tool = Tool::new(prompt.name())
        .description(prompt.body(facts)?)
        .string("query", prompt.param("query", facts)?)
        .enumerated(
            "freshness",
            Freshness::ALL.map(Freshness::name),
            prompt.param("freshness", facts)?,
        )
        .optional("freshness")
        .build()
        .map_err(|error| Error::Undeclarable {
            name: prompt.name().to_owned(),
            reason: error.to_string(),
        })?;

    let web = web.clone();
    Ok(Function::new(tool, move |input: Value| {
        let web = web.clone();
        async move { run(&web, input).await }
    }))
}

async fn run(web: &Web, input: Value) -> std::result::Result<Reply, String> {
    let args: Args =
        serde_json::from_value(input).map_err(|error| format!("invalid arguments: {error}"))?;
    let freshness = match args.freshness.as_deref() {
        None => None,
        Some(name) => Some(
            Freshness::from_name(name)
                .ok_or_else(|| format!("\"{name}\" is not day, week, month or year"))?,
        ),
    };
    match web.search(Query::new(&args.query).within(freshness)).await {
        Ok(found) if found.is_empty() => Ok(Reply::new("Nothing was found.")),
        Ok(found) => Ok(Reply::new(told(&found))),
        Err(WebError::Keyless) => Err(KEYLESS.to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

fn told(found: &[Found]) -> String {
    let mut told = String::new();
    for (index, page) in found.iter().enumerate() {
        if index > 0 {
            told.push_str("\n\n");
        }
        let _ = write!(told, "{}. {}\n{}", index + 1, page.title, page.address);
        let about: Vec<&str> = page
            .published
            .as_deref()
            .into_iter()
            .chain([page.excerpt.as_str()])
            .filter(|part| !part.is_empty())
            .collect();
        if !about.is_empty() {
            let _ = write!(told, "\n{}", about.join(" · "));
        }
    }
    told
}
