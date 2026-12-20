use std::future::Future;

use rikka_net::ServiceRuntime;
use tokio::runtime::Handle;

use crate::error::{Error, Result};

static RUNTIME: ServiceRuntime = ServiceRuntime::new("rikka-discord");

pub(crate) fn handle() -> Handle {
    RUNTIME.handle()
}

pub(crate) async fn run<T, F>(handle: &Handle, work: F) -> Result<T>
where
    F: Future<Output = Result<T>> + Send + 'static,
    T: Send + 'static,
{
    handle.spawn(work).await.map_err(|_| Error::Cancelled)?
}
