use std::error::Error as StdError;

type Source = Box<dyn StdError + Send + Sync>;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum FeedError {
    #[error("signed out: {0}")]
    SignedOut(Source),

    #[error(transparent)]
    Failed(Source),

    #[error("invalid event payload: {0}")]
    InvalidEvent(#[from] serde_json::Error),
}

pub trait ApiFailure {
    fn api(&self) -> Option<&rikka_proton_api::Error>;

    fn is_signed_out(&self) -> bool {
        self.api()
            .is_some_and(rikka_proton_api::Error::is_signed_out)
    }
}

impl FeedError {
    #[must_use]
    pub fn is_signed_out(&self) -> bool {
        matches!(self, FeedError::SignedOut(_))
    }
}

impl<E> From<E> for FeedError
where
    E: ApiFailure + StdError + Send + Sync + 'static,
{
    fn from(error: E) -> FeedError {
        match error.is_signed_out() {
            true => FeedError::SignedOut(Box::new(error)),
            false => FeedError::Failed(Box::new(error)),
        }
    }
}
