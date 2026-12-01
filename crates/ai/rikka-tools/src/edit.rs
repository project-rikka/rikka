use std::sync::Arc;

use rikka_agent::{Function, Reply};
use rikka_file_edit::{Edit, EditOutcome, EditRequest};
use rikka_llm::{Schema, Tool, Value};
use rikka_prompt::{Facts, Prompt};
use serde::Deserialize;

use crate::error::{Error, Result};
use crate::file_access::FileAccess;
use crate::path_instructions::PathInstructions;

const PATH: &str = "path";
const EDITS: &str = "edits";
const OLD_STRING: &str = "old_string";
const NEW_STRING: &str = "new_string";
const OLD_STRING_END: &str = "old_string_end";
const REPLACE_ALL: &str = "replace_all";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    path: String,
    edits: Vec<RawEdit>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEdit {
    old_string: String,
    new_string: String,
    old_string_end: Option<String>,
    #[serde(default)]
    replace_all: bool,
}

impl RawEdit {
    fn into_edit(self) -> std::result::Result<Edit, String> {
        let edit = Edit::new(self.old_string, self.new_string);
        match (self.old_string_end, self.replace_all) {
            (Some(_), true) => Err(format!(
                "{OLD_STRING_END} and {REPLACE_ALL} cannot be set together"
            )),
            (Some(end), false) => Ok(edit.through(end)),
            (None, true) => Ok(edit.everywhere()),
            (None, false) => Ok(edit),
        }
    }
}

pub(crate) fn declare(
    access: &Arc<FileAccess>,
    prompt: &Prompt,
    facts: &Facts,
) -> Result<Function> {
    let tool = Tool::new(prompt.name())
        .description(prompt.body(facts)?)
        .string(PATH, prompt.param(PATH, facts)?)
        .param(EDITS, edits(prompt, facts)?)
        .build()
        .map_err(|error| Error::Undeclarable {
            name: prompt.name().to_owned(),
            reason: error.to_string(),
        })?;

    let access = Arc::clone(access);
    Ok(Function::new(tool, move |input: Value| {
        let access = Arc::clone(&access);
        async move {
            tokio::task::spawn_blocking(move || run(&access, input))
                .await
                .map_err(|error| format!("nothing was edited: {error}"))?
        }
    }))
}

fn edits(prompt: &Prompt, facts: &Facts) -> Result<Schema> {
    let item = Schema::object()
        .param(
            OLD_STRING,
            Schema::string().describe(prompt.param(OLD_STRING, facts)?),
        )
        .param(
            NEW_STRING,
            Schema::string().describe(prompt.param(NEW_STRING, facts)?),
        )
        .optional(
            OLD_STRING_END,
            Schema::string().describe(prompt.param(OLD_STRING_END, facts)?),
        )
        .optional(
            REPLACE_ALL,
            Schema::boolean().describe(prompt.param(REPLACE_ALL, facts)?),
        )
        .closed();
    Ok(Schema::array(item).describe(prompt.param(EDITS, facts)?))
}

fn run(access: &FileAccess, input: Value) -> std::result::Result<Reply, String> {
    let args: Args =
        serde_json::from_value(input).map_err(|error| format!("invalid arguments: {error}"))?;
    let edits = args
        .edits
        .into_iter()
        .enumerate()
        .map(|(index, edit)| {
            edit.into_edit()
                .map_err(|error| format!("invalid edit {}: {error}", index + 1))
        })
        .collect::<std::result::Result<Vec<Edit>, String>>()?;

    let outcome = access
        .history
        .edit(
            &access.files,
            &EditRequest {
                path: &args.path,
                edits,
            },
        )
        .map_err(|error| error.to_string())?;

    Ok(edit_reply(access.aside.as_ref(), outcome))
}

fn edit_reply(aside: &dyn PathInstructions, outcome: EditOutcome) -> Reply {
    let mut summary = outcome.summary;
    if !outcome.excerpt.is_empty() {
        summary = format!("{summary}\n{}", outcome.excerpt);
    }
    if let Some(guides) = aside.instructions_for(&[outcome.path]) {
        summary = format!("{summary}\n\n{guides}");
    }

    let reply = Reply::new(summary);
    match serde_json::to_value(&outcome.change) {
        Ok(change) => reply.detail(change),
        Err(_) => reply,
    }
}
