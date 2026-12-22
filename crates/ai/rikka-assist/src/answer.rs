use rikka_tool::{Progress, Reply};
use tokio::sync::oneshot;

/// A refusal that can be told after news of what the person did.
pub trait Refusal: Sized {
    #[must_use]
    fn after(self, news: String) -> Self;
}

impl Refusal for String {
    fn after(self, news: String) -> String {
        format!("{news}\n{self}")
    }
}

/// Where a window answers one call, headed by what the person did before it.
pub struct Answer<E> {
    sender: oneshot::Sender<Result<Reply, E>>,
    progress: Progress,
    news: Option<String>,
}

impl<E> Answer<E> {
    #[must_use]
    pub fn new(sender: oneshot::Sender<Result<Reply, E>>, progress: Progress) -> Answer<E> {
        Answer {
            sender,
            progress,
            news: None,
        }
    }

    /// Adds news to what the answer already tells.
    #[must_use]
    pub fn telling(mut self, news: Option<String>) -> Answer<E> {
        self.news = match (self.news, news) {
            (Some(told), Some(news)) => Some(format!("{told}\n{news}")),
            (told, news) => told.or(news),
        };
        self
    }

    #[must_use]
    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    /// Whether the caller stopped waiting.
    #[must_use]
    pub fn is_unheard(&self) -> bool {
        self.sender.is_closed()
    }

    /// Waits until the caller stops waiting.
    pub async fn unheard(&mut self) {
        self.sender.closed().await;
    }
}

impl<E: Refusal> Answer<E> {
    pub fn send(self, result: Result<Reply, E>) {
        let result = match self.news {
            None => result,
            Some(news) => result
                .map(|reply| reply.prefaced(&format!("{news}\n")))
                .map_err(|refusal| refusal.after(news)),
        };
        let _ = self.sender.send(result);
    }
}

impl<E> std::fmt::Debug for Answer<E> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Answer")
            .field("progress", &self.progress)
            .field("news", &self.news)
            .finish_non_exhaustive()
    }
}
