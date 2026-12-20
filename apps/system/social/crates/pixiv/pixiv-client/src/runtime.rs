use std::future::Future;

use pixiv_api::{Error, Result};
use rikka_net::ServiceRuntime;
use tokio::runtime::Handle;

static RUNTIME: ServiceRuntime = ServiceRuntime::new("rikka-pixiv");

pub(crate) fn handle() -> Handle {
    RUNTIME.handle()
}

pub(crate) async fn run<T, F>(work: F) -> Result<T>
where
    F: Future<Output = Result<T>> + Send + 'static,
    T: Send + 'static,
{
    RUNTIME.run(work, Error::Cancelled).await
}
