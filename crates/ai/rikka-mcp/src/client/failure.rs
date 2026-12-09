use serde_json::Value;

use crate::client::link::LinkError;
use crate::protocol::ErrorObject;

#[derive(Debug, thiserror::Error)]
pub enum Failure {
    #[error("{}", .0.message)]
    Refused(ErrorObject),

    #[error(transparent)]
    Link(#[from] LinkError),

    #[error("the connection closed before the answer")]
    Closed,

    #[error("{0}")]
    Lost(String),

    #[error("the answer is not the one asked for")]
    Unexpected(#[source] serde_json::Error),

    #[error("the server asks for input this client cannot give")]
    InputRequired,

    #[error("the server answered with an unknown result type \"{0}\"")]
    UnknownResult(String),

    #[error("the call is not an object: {0}")]
    NotAnObject(Value),

    #[error("the server speaks none of this client's protocol versions (it offers {})", .0.join(", "))]
    Unsupported(Vec<String>),
}
