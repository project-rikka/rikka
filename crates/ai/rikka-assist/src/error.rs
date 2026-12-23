use std::path::PathBuf;

use crate::hosts::McpHost;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error(
        "\"{0}\" cannot name an app's tools: use 1 to 24 ASCII letters and digits, a letter first"
    )]
    Unnamable(String),

    #[error("process already offers {offered}'s tools and cannot offer {requested}'s")]
    Offered { offered: String, requested: String },

    #[error("cannot offer tool {tool}: {reason}")]
    Unofferable { tool: String, reason: &'static str },

    #[error("no folder for app tools: the session has no runtime directory")]
    Sessionless,

    #[error("failed to offer tools: {0}")]
    Unoffered(#[from] std::io::Error),

    #[error("failed to relay the app's tools: {0}")]
    Unrelayed(#[source] std::io::Error),

    #[error("{} does not describe its tools: {reason}", program.display())]
    Undescribed { program: PathBuf, reason: String },

    #[error("failed to prepare the kit's prompts: {0}")]
    Unprepared(String),

    #[error(
        "{what} is {length} characters, more than the {most} every MCP client shows; move detail to a guide"
    )]
    Overlong {
        what: String,
        length: usize,
        most: usize,
    },

    #[error(transparent)]
    Prompt(#[from] rikka_prompt::Error),

    #[error("cannot declare tool `{name}`")]
    Declaration {
        name: String,
        #[source]
        source: rikka_tool::Error,
    },
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RegisterError {
    #[error("{} is not installed", .0.name())]
    Absent(McpHost),

    #[error("failed to read {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("{} is not a JSON object with an mcpServers object", .0.display())]
    Malformed(PathBuf),

    #[error("failed to write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to run {program}: {source}")]
    Run {
        program: String,
        #[source]
        source: std::io::Error,
    },

    #[error("{program} refused: {output}")]
    Refused { program: String, output: String },

    #[error(transparent)]
    Open(#[from] rikka_open::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
