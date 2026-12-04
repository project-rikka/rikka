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

    #[error("no desktop session to offer tools to")]
    Sessionless,

    #[error("failed to offer tools: {0}")]
    Unoffered(#[from] std::io::Error),

    #[error("failed to prepare the kit's prompts: {0}")]
    Unprepared(String),

    #[error(transparent)]
    Prompt(#[from] rikka_prompt::Error),

    #[error("cannot declare tool `{name}`")]
    Declaration {
        name: String,
        #[source]
        source: rikka_tool::Error,
    },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
