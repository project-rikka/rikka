#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Tube(#[from] rikka_innertube::Error),

    #[error("{0}")]
    Restricted(String),

    #[error("{0}")]
    Unplayable(String),

    #[error("{0}")]
    Upcoming(String),

    #[error("{0} offers no stream this client can play")]
    NoStream(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
