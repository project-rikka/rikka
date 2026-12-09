use crate::actor::ActorId;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("the devtools connection closed")]
    Disconnected,
    #[error("{actor} refused the request: {error}: {message}")]
    Refused {
        actor: ActorId,
        error: String,
        message: String,
    },
    #[error("malformed packet from {actor}: {reason}")]
    Malformed { actor: ActorId, reason: String },
    #[error("the devtools engine is unavailable: {0}")]
    Engine(String),
}

impl Error {
    pub(crate) fn malformed(actor: &ActorId, reason: impl ToString) -> Error {
        Error::Malformed {
            actor: actor.clone(),
            reason: reason.to_string(),
        }
    }

    #[must_use]
    pub fn is_missing_actor(&self) -> bool {
        matches!(self, Error::Refused { error, .. } if error == "noSuchActor")
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
