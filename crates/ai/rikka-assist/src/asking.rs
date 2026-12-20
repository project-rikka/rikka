use std::future::Future;
use std::time::Duration;

use tokio::sync::oneshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unanswered {
    #[error("the window has closed")]
    Closed,

    #[error("the window closed before it answered")]
    Dropped,

    #[error("the window did not answer in time")]
    Late,
}

/// Hands a reply sender to the window through `send` and waits for the reply,
/// at most `patience` when given.
pub fn ask<T, S>(
    send: impl FnOnce(oneshot::Sender<T>) -> Result<(), S>,
    patience: Option<Duration>,
) -> impl Future<Output = Result<T, Unanswered>> + Send + 'static
where
    T: Send + 'static,
{
    let (reply, replied) = oneshot::channel();
    let sent = send(reply).is_ok();
    async move {
        if !sent {
            return Err(Unanswered::Closed);
        }
        match patience {
            Some(patience) => match tokio::time::timeout(patience, replied).await {
                Ok(answer) => answer.map_err(|_| Unanswered::Dropped),
                Err(_) => Err(Unanswered::Late),
            },
            None => replied.await.map_err(|_| Unanswered::Dropped),
        }
    }
}
