use std::future::Future;

use rikka_net::ServiceRuntime;
use twitter_core::{Error, Result};

static RUNTIME: ServiceRuntime = ServiceRuntime::new("rikka-twitter");

pub(crate) async fn run<T, F>(work: F) -> Result<T>
where
    F: Future<Output = Result<T>> + Send + 'static,
    T: Send + 'static,
{
    RUNTIME.run(work, Error::Cancelled).await
}
